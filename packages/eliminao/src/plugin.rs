//! El plugin: enlaza el host con la lógica de `logic` y los dibujos de `view`.

use serde::Deserialize;
use serde::de::{DeserializeOwned, IgnoredAny};
use yapfast_pdk::prelude::*;

use crate::logic::{
    MAX_TRIES, Outgoing, Scope, Scopes, Task, claim, format_duration, match_prefix, next_due,
    parse_duration, parse_presets, parse_wait, preview, refresh_ms, retry_ms, server_of,
    wait_for_next,
};
use crate::view;

const SCOPES: &str = "scopes";
const TASKS: &str = "tasks";
/// Un único temporizador apunta siempre al borrado más próximo.
const DUE: &str = "due";
/// Refresca la cuenta atrás que se ve bajo los mensajes.
const TICK: &str = "tick";
/// Al arrancar, deja que la sesión de Discord se conecte antes de borrar lo que
/// caducó con la app cerrada.
const STARTUP_GRACE: u64 = 10_000;
/// Espera ante un rechazo del límite de envíos que no dice cuánto.
const RATE_WAIT: u64 = 10_000;

/// Lo que hace falta de un mensaje recién creado. Se lee a mano en vez de con
/// `Event::message`, que decodifica la vista entera y engorda el módulo.
#[derive(Deserialize)]
struct Created {
    id: String,
    room: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    body_raw: String,
    #[serde(default)]
    attachments: Vec<IgnoredAny>,
}

/// La fila por la que pregunta `yf_decorate`, con lo que se usa de ella.
#[derive(Deserialize)]
struct Row {
    message: String,
    #[serde(default)]
    own: bool,
}

#[derive(Clone)]
enum Dialog {
    /// El panel del reloj, para una sala.
    Room(String),
    /// "Borrar dentro de…" de un mensaje.
    Message { room: String, message: String },
}

#[derive(Default)]
struct Eliminao {
    scopes: Scopes,
    tasks: Vec<Task>,
    /// Lo enviado con tiempo que aún no ha vuelto con su id.
    outgoing: Vec<Outgoing>,
    /// La conversación abierta.
    room: Option<String>,
    dialog: Option<Dialog>,
    /// Lo escrito en el campo de tiempo a medida del diálogo.
    custom: String,
    invalid: bool,
}

fn setting<T: DeserializeOwned>(key: &str, default: T) -> T {
    settings::get(key).ok().flatten().unwrap_or(default)
}

fn presets() -> Vec<u64> {
    parse_presets(&setting("presets", "30s, 5m, 1h, 1d".to_owned()))
}

fn toast(text: &str) {
    let _ = call::post(method::UI_TOAST, json!({ "text": text }));
}

fn close_dialog() {
    let _ = call::post(method::UI_CLEAR_SLOT, json!({ "slot": "dialog" }));
}

impl Eliminao {
    fn save_scopes(&self) -> Result<()> {
        storage::set(SCOPES, &self.scopes)
    }

    /// Guarda las tareas, borra lo que ya toca, rearma los temporizadores y
    /// redibuja lo que enseña la cuenta atrás.
    fn sync(&mut self, now: u64) -> Result<()> {
        self.pump(now);
        storage::set(TASKS, &self.tasks)?;
        self.arm(now, 0)?;
        app::redecorate()?;
        self.draw_dialog(now);
        Ok(())
    }

    fn arm(&self, now: u64, floor: u64) -> Result<()> {
        match wait_for_next(&self.tasks, now) {
            Some(wait) => timers::after(wait.max(floor), DUE)?,
            None => timers::cancel(DUE)?,
        }
        match refresh_ms(&self.tasks, now) {
            Some(every) => timers::after(every, TICK),
            None => timers::cancel(TICK),
        }
    }

    /// La cola de borrado: de uno en uno, por orden, respetando el límite del host.
    ///
    /// `messages.delete` responde en cuanto lo pasa a la app, no cuando Discord
    /// lo borra; la confirmación es el `message_delete`, y mientras no llega la
    /// tarea se reintenta cada vez más tarde.
    fn pump(&mut self, now: u64) {
        while let Some(i) = next_due(&self.tasks, now) {
            let task = &mut self.tasks[i];
            if task.tries >= MAX_TRIES {
                log::warn(format!(
                    "{} no se pudo borrar; se deja de intentar",
                    task.message
                ));
                self.tasks.remove(i);
                continue;
            }
            let answer = call::send(
                method::MESSAGES_DELETE,
                json!({ "room": task.room, "message": task.message }),
            );
            if let Ok(HostReturn::Denied { reason }) = answer {
                // Se aplaza todo lo que tocaba, así el orden se mantiene.
                let wait = parse_wait(&reason).unwrap_or(RATE_WAIT);
                for task in self.tasks.iter_mut().filter(|t| t.due <= now) {
                    task.due = now + wait;
                }
                return;
            }
            task.tries += 1;
            task.due = now + retry_ms(task.tries);
        }
    }

    /// Programa (o reprograma) el borrado de un mensaje.
    fn schedule(&mut self, room: String, message: String, due: u64, preview: String) {
        match self.tasks.iter_mut().find(|t| t.message == message) {
            Some(task) => {
                task.due = due;
                task.tries = 0;
            }
            None => self.tasks.push(Task {
                message,
                room,
                due,
                tries: 0,
                preview,
            }),
        }
    }

    fn cancel(&mut self, message: &str) -> bool {
        let before = self.tasks.len();
        self.tasks.retain(|t| t.message != message);
        self.tasks.len() != before
    }

    fn draw_button(&self) {
        let scope = self
            .room
            .as_deref()
            .map_or(self.scopes.global, |room| self.scopes.get(room));
        let _ = call::post(
            method::UI_SET_SLOT,
            json!({ "slot": "composer", "tree": view::clock(scope) }),
        );
    }

    fn draw_dialog(&self, now: u64) {
        let (tree, subject) = match &self.dialog {
            None => return,
            Some(Dialog::Room(room)) => {
                let mut pending: Vec<&Task> =
                    self.tasks.iter().filter(|t| t.room == *room).collect();
                pending.sort_by_key(|t| t.due);
                let prefix: String = setting("prefix", "!t".to_owned());
                let tree = view::room_dialog(&view::RoomDialog {
                    scope: self.scopes.get(room),
                    kind: self.scopes.kind(room),
                    in_server: server_of(room).is_some(),
                    presets: &presets(),
                    custom: &self.custom,
                    invalid: self.invalid,
                    prefix: prefix.trim(),
                    pending,
                    now,
                });
                (tree, room)
            }
            Some(Dialog::Message { message, .. }) => {
                let task = self.tasks.iter().find(|t| t.message == *message);
                (
                    view::message_dialog(task, &presets(), &self.custom, self.invalid, now),
                    message,
                )
            }
        };
        let _ = call::post(
            method::UI_OPEN_DIALOG,
            json!({ "tree": tree, "subject": subject }),
        );
    }

    fn open_dialog(&mut self, dialog: Dialog, now: u64) {
        self.dialog = Some(dialog);
        self.custom.clear();
        self.invalid = false;
        self.draw_dialog(now);
    }

    /// El tiempo escrito en el campo, o `None` (y el aviso) si no vale.
    fn custom_ms(&mut self) -> Option<u64> {
        let ms = parse_duration(&self.custom).filter(|&ms| ms > 0);
        self.invalid = ms.is_none();
        if ms.is_some() {
            self.custom.clear();
        }
        ms
    }

    fn on_menu(
        &mut self,
        action: &str,
        message: String,
        open: Option<&str>,
        now: u64,
    ) -> Result<()> {
        let room = match self.tasks.iter().find(|t| t.message == message) {
            Some(task) => task.room.clone(),
            None => match open {
                Some(room) => room.to_owned(),
                None => return Ok(()),
            },
        };
        match action {
            "schedule" => self.open_dialog(Dialog::Message { room, message }, now),
            // La fila sale en todos tus mensajes: el menú no sabe cuáles tienen borrado.
            "cancel" if !self.cancel(&message) => toast("Este mensaje no tiene borrado programado"),
            "cancel" => self.sync(now)?,
            "delete" => {
                self.schedule(room, message, now, "Mensaje".into());
                self.sync(now)?;
            }
            _ => {}
        }
        Ok(())
    }

    fn on_room_dialog(&mut self, room: &str, id: &str, value: &str, now: u64) -> Result<()> {
        match id {
            "custom" => {
                // Se guarda sin redibujar: el campo ya enseña lo que se escribe.
                self.custom = value.to_owned();
                return Ok(());
            }
            "scope" => {
                if let Some(kind) = view::scope_from_label(value) {
                    self.scopes.set_kind(room, kind);
                }
            }
            "apply" => {
                if let Some(ms) = self.custom_ms() {
                    *self.scopes.get_mut(room) = Scope {
                        enabled: true,
                        ms,
                        ..self.scopes.get(room)
                    };
                }
            }
            "once" => self.scopes.get_mut(room).once = value == "true",
            "off" => self.scopes.get_mut(room).enabled = false,
            "cancel-all" => {
                self.tasks.retain(|t| t.room != room);
                return self.sync(now);
            }
            _ => {
                if let Some(ms) = id.strip_prefix("preset:").and_then(|ms| ms.parse().ok()) {
                    let scope = self.scopes.get_mut(room);
                    scope.ms = ms;
                    scope.enabled = true;
                } else if let Some(message) = id.strip_prefix("cancel:") {
                    self.cancel(message);
                    return self.sync(now);
                } else if let Some(message) = id.strip_prefix("now:") {
                    self.schedule(room.to_owned(), message.to_owned(), now, "Mensaje".into());
                    return self.sync(now);
                }
            }
        }
        self.save_scopes()?;
        self.draw_button();
        self.draw_dialog(now);
        Ok(())
    }

    fn on_message_dialog(
        &mut self,
        room: String,
        message: String,
        id: &str,
        value: &str,
        now: u64,
    ) -> Result<()> {
        let ms = match id {
            "custom" => {
                self.custom = value.to_owned();
                return Ok(());
            }
            "apply" => match self.custom_ms() {
                Some(ms) => ms,
                None => {
                    self.draw_dialog(now);
                    return Ok(());
                }
            },
            "now" => 0,
            "cancel" => {
                self.cancel(&message);
                self.dialog = None;
                close_dialog();
                return self.sync(now);
            }
            _ => match id.strip_prefix("preset:").and_then(|ms| ms.parse().ok()) {
                Some(ms) => ms,
                None => return Ok(()),
            },
        };
        self.dialog = None;
        close_dialog();
        self.schedule(room, message, now + ms, "Mensaje".into());
        self.sync(now)
    }

    /// El atajo: enciende o apaga el ámbito que manda en el chat abierto, con su último tiempo.
    fn toggle(&mut self, now: u64) -> Result<()> {
        let Some(room) = self.room.clone() else {
            toast("Abre un chat para usar el atajo de Eliminao");
            return Ok(());
        };
        let scope = self.scopes.get_mut(&room);
        scope.enabled = !scope.enabled;
        toast(&if scope.enabled {
            format!("Eliminao activado · {}", format_duration(scope.ms))
        } else {
            "Eliminao desactivado".to_owned()
        });
        self.save_scopes()?;
        self.draw_button();
        self.draw_dialog(now);
        Ok(())
    }

    fn handle_input(&mut self, ctx: &Context<'_>, input: Input) -> Result<()> {
        let now = app::now_ms()?;
        match input {
            Input::Menu { action, target } => self.on_menu(&action, target, ctx.room(), now),
            Input::Widget { slot, subject, .. } if slot == "composer" => {
                self.room = Some(subject.clone());
                self.open_dialog(Dialog::Room(subject), now);
                Ok(())
            }
            Input::Widget {
                slot, id, value, ..
            } if slot == "dialog" => match self.dialog.clone() {
                Some(Dialog::Room(room)) => self.on_room_dialog(&room, &id, &value, now),
                Some(Dialog::Message { room, message }) => {
                    self.on_message_dialog(room, message, &id, &value, now)
                }
                None => Ok(()),
            },
            Input::Dismissed { slot } if slot == "dialog" => {
                self.dialog = None;
                Ok(())
            }
            Input::Keybind { action } if action == "toggle" => self.toggle(now),
            _ => Ok(()),
        }
    }

    /// La línea bajo un mensaje propio pendiente de borrar.
    fn decorate(&self, row: &Row) -> Option<json::Value> {
        if !row.own || !setting("countdown", true) {
            return None;
        }
        let task = self.tasks.iter().find(|t| t.message == row.message)?;
        let now = app::now_ms().ok()?;
        Some(json!({ "annotation": { "text": view::countdown(task, now), "tone": "muted" } }))
    }
}

impl Plugin for Eliminao {
    fn activate(&mut self, _ctx: &Context<'_>, _activation: Activation) -> Result<()> {
        self.scopes = storage::get(SCOPES)?.unwrap_or_default();
        self.tasks = storage::get(TASKS)?.unwrap_or_default();
        self.arm(app::now_ms()?, STARTUP_GRACE)?;
        self.draw_button();
        Ok(())
    }

    fn timer(&mut self, _ctx: &Context<'_>, tag: &str) -> Result<()> {
        let now = app::now_ms()?;
        match tag {
            DUE => self.sync(now),
            // El diálogo no se redibuja aquí: pisaría lo que se esté escribiendo en su campo.
            TICK => {
                self.arm(now, 0)?;
                app::redecorate()
            }
            _ => Ok(()),
        }
    }

    fn event(&mut self, _ctx: &Context<'_>, event: Event) -> Result<()> {
        match &event {
            Event::RoomSelected(_) => {
                self.room = event.room().map(str::to_owned);
                self.draw_button();
            }
            Event::MessageCreate(_) if event.is_own() && !self.outgoing.is_empty() => {
                let Ok(message) = Created::deserialize(event.payload()) else {
                    return Ok(());
                };
                let now = app::now_ms()?;
                let bodies = [message.body.as_str(), message.body_raw.as_str()];
                if let Some(sent) = claim(&mut self.outgoing, &message.room, &bodies, now) {
                    let preview = preview(&message.body, message.attachments.len());
                    self.schedule(message.room, message.id, sent.at + sent.ms, preview);
                    self.sync(now)?;
                }
            }
            Event::MessageDelete(_) => {
                let Some(id) = event.payload()["id"].as_str() else {
                    return Ok(());
                };
                let Some(i) = self.tasks.iter().position(|t| t.message == id) else {
                    return Ok(());
                };
                // Con intentos es que lo borró la cola; si no, se borró por otra vía.
                if self.tasks.remove(i).tries > 0 && setting("notify", false) {
                    toast("Mensaje eliminado");
                }
                self.sync(app::now_ms()?)?;
            }
            _ => {}
        }
        Ok(())
    }

    fn hook(&mut self, _ctx: &Context<'_>, hook: HookRequest) -> Result<HookOutcome> {
        let (HookKind::MessagePreSend, Some(draft)) = (hook.hook, hook.draft()) else {
            return Ok(HookOutcome::unchanged());
        };
        let prefix: String = setting("prefix", "!t".to_owned());
        let (ms, body, outcome) =
            match match_prefix(&draft.body, &prefix, !draft.attachments.is_empty()) {
                // El prefijo manda sobre la configuración y no gasta el "solo el siguiente".
                Some((ms, rest)) => {
                    let changed = Draft {
                        body: rest.to_owned(),
                        ..draft.clone()
                    };
                    (ms, rest.to_owned(), HookOutcome::changed_draft(changed))
                }
                None => {
                    let scope = self.scopes.get(&draft.room);
                    if !scope.enabled {
                        return Ok(HookOutcome::unchanged());
                    }
                    if scope.once {
                        self.scopes.get_mut(&draft.room).enabled = false;
                        self.save_scopes()?;
                        self.draw_button();
                    }
                    (scope.ms, draft.body.clone(), HookOutcome::unchanged())
                }
            };
        if ms > 0 {
            self.outgoing.push(Outgoing {
                room: draft.room.clone(),
                body,
                at: app::now_ms()?,
                ms,
            });
        }
        Ok(outcome)
    }

    fn input(&mut self, ctx: &Context<'_>, input: Input) {
        if let Err(error) = self.handle_input(ctx, input) {
            log::error(format!("{error}"));
        }
    }
}

yapfast_plugin!(Eliminao);

/// `yf_decorate`, que el macro del PDK no escribe: el host lo llama por cada
/// mensaje en pantalla y guarda la respuesta hasta el siguiente `ui.redecorate`.
mod decorate_export {
    use yapfast_pdk::extism_pdk::{self, FnResult};
    use yapfast_pdk::json;

    #[extism_pdk::plugin_fn]
    pub fn yf_decorate(input: String) -> FnResult<String> {
        let decoration = json::from_str::<super::Row>(&input)
            .ok()
            .and_then(|row| super::YAPFAST_PLUGIN.with(|plugin| plugin.borrow().decorate(&row)));
        Ok(decoration.map_or_else(|| "null".into(), |value| value.to_string()))
    }
}
