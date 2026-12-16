//! Los árboles de widgets que dibuja Yapfast: el reloj del compositor y los diálogos.

use yapfast_pdk::json::{Value, json};

use crate::logic::{MAX_MS, MIN_MS, Scope, ScopeKind, Task, format_clock, format_duration};

/// Lo que se ve de un chat como mucho en la lista de pendientes, para no pasar
/// del tope de celdas de un diálogo.
const PENDING_SHOWN: usize = 10;
/// Los tiempos rápidos que caben en una fila sin pasarse de celdas.
const PRESETS_SHOWN: usize = 12;

/// En el orden de `ScopeKind`, que lo indexa.
const SCOPES: [(ScopeKind, &str, &str); 3] = [
    (ScopeKind::Chat, "Este chat", "en este chat"),
    (ScopeKind::Server, "Este servidor", "en este servidor"),
    (ScopeKind::Global, "Global", "en todos los chats"),
];

pub fn scope_from_label(label: &str) -> Option<ScopeKind> {
    SCOPES
        .iter()
        .find(|(_, l, _)| *l == label)
        .map(|(kind, ..)| *kind)
}

fn label(kind: ScopeKind) -> (&'static str, &'static str) {
    let (_, label, place) = SCOPES[kind as usize];
    (label, place)
}

fn row(cells: Value) -> Value {
    json!({ "cells": cells })
}

fn text(kind: &str, words: impl Into<String>) -> Value {
    row(json!([{ "kind": kind, "text": words.into() }]))
}

/// El reloj junto al compositor: iluminado y con el tiempo al lado mientras está activo.
pub fn clock(scope: Scope) -> Value {
    let mut cells = vec![json!({
        "kind": "button",
        "id": "open",
        "icon": "clock",
        "text": if scope.enabled {
            format!("Eliminao: {}{}", format_duration(scope.ms), if scope.once { " · solo el siguiente" } else { "" })
        } else {
            "Eliminao: desactivado".into()
        },
        "selected": scope.enabled,
    })];
    if scope.enabled {
        let once = if scope.once { "1× " } else { "" };
        cells.push(json!({ "kind": "button", "id": "open-time", "text": format!("{once}{}", format_duration(scope.ms)) }));
    }
    json!({ "rows": [row(cells.into())] })
}

/// Los tiempos rápidos, el campo a medida y su "Aplicar".
fn times(presets: &[u64], chosen: Option<u64>, custom: &str, prefix: &str) -> Vec<Value> {
    let chips: Vec<Value> = presets
        .iter()
        .take(PRESETS_SHOWN)
        .map(|&ms| {
            json!({
                "kind": "button",
                "id": format!("preset:{ms}"),
                "text": format!("{prefix}{}", format_duration(ms)),
                "variant": if chosen == Some(ms) { "primary" } else { "secondary" },
                "small": true,
            })
        })
        .collect();
    vec![
        text("caption", "Tiempos rápidos"),
        row(chips.into()),
        row(json!([
            { "kind": "input", "id": "custom", "text": "Personalizado: 2h30m, 45s…", "value": custom },
            { "kind": "button", "id": "apply", "text": "Aplicar", "small": true },
        ])),
    ]
}

fn invalid_hint() -> String {
    format!(
        "Formato no válido. Entre {} y {}.",
        format_duration(MIN_MS),
        format_duration(MAX_MS)
    )
}

pub struct RoomDialog<'a> {
    pub scope: Scope,
    pub kind: ScopeKind,
    pub in_server: bool,
    pub presets: &'a [u64],
    pub custom: &'a str,
    pub invalid: bool,
    pub prefix: &'a str,
    pub pending: Vec<&'a Task>,
    pub now: u64,
}

/// El panel del reloj: ámbito, tiempos, "solo el siguiente", desactivar y pendientes.
pub fn room_dialog(d: &RoomDialog) -> Value {
    let (scope_label, scope_where) = label(d.kind);
    let options: Vec<&str> = SCOPES
        .iter()
        .filter(|(kind, ..)| d.in_server || *kind != ScopeKind::Server)
        .map(|(_, l, _)| *l)
        .collect();
    let chosen = d.scope.enabled.then_some(d.scope.ms);

    let mut rows = vec![
        text("title", "Eliminao"),
        row(
            json!([{ "kind": "segmented", "id": "scope", "options": options, "value": scope_label }]),
        ),
    ];
    rows.extend(times(d.presets, chosen, d.custom, ""));
    let hint = if d.invalid {
        invalid_hint()
    } else if d.scope.enabled {
        format!("Actual: {} {scope_where}", format_duration(d.scope.ms))
    } else {
        format!("Desactivado {scope_where}")
    };
    rows.push(row(json!([{ "kind": "muted", "text": hint, "tone": if d.invalid { "warning" } else { "muted" } }])));
    rows.push(row(json!([{
        "kind": "toggle",
        "id": "once",
        "text": "Solo el siguiente mensaje",
        "description": "Se desactiva solo después de enviar uno",
        "checked": d.scope.once,
    }])));
    if d.scope.enabled {
        rows.push(row(
            json!([{ "kind": "button", "id": "off", "text": "Desactivar", "end": true }]),
        ));
    }

    if !d.pending.is_empty() {
        rows.push(row(json!([
            { "kind": "caption", "text": format!("Pendientes en este chat · {}", d.pending.len()) },
            { "kind": "button", "id": "cancel-all", "text": "Cancelar todos", "variant": "ghost", "small": true, "end": true },
        ])));
        for task in d.pending.iter().take(PENDING_SHOWN) {
            rows.push(row(json!([{
                "kind": "item",
                "text": task.preview,
                "description": countdown(task, d.now),
                "cells": [
                    { "kind": "button", "id": format!("cancel:{}", task.message), "text": "Cancelar" },
                    { "kind": "button", "id": format!("now:{}", task.message), "text": "Borrar ya", "variant": "danger" },
                ],
            }])));
        }
    }

    let mut footer =
        "Activar o desactivar: el atajo de Ajustes › Atajos (Alt+T de serie).".to_owned();
    if !d.prefix.is_empty() {
        footer += &format!(" Un solo mensaje: `{} 30s hola`.", d.prefix);
    }
    rows.push(text("muted", footer));
    json!({ "rows": rows })
}

/// "Borrar dentro de…" sobre un mensaje concreto.
pub fn message_dialog(
    task: Option<&Task>,
    presets: &[u64],
    custom: &str,
    invalid: bool,
    now: u64,
) -> Value {
    let mut rows = vec![text("title", "Borrar dentro de…")];
    rows.extend(times(presets, None, custom, "En "));
    if invalid {
        rows.push(row(
            json!([{ "kind": "muted", "text": invalid_hint(), "tone": "warning" }]),
        ));
    }
    if let Some(task) = task {
        rows.push(row(json!([
            { "kind": "muted", "text": countdown(task, now) },
            { "kind": "button", "id": "cancel", "text": "Cancelar borrado", "end": true },
            { "kind": "button", "id": "now", "text": "Borrar ya", "variant": "danger", "end": true },
        ])));
    }
    json!({ "rows": rows })
}

/// "⏳ se borra en 4:32", o "borrando…" mientras se espera la confirmación.
pub fn countdown(task: &Task, now: u64) -> String {
    if task.tries > 0 {
        "⏳ borrando…".into()
    } else {
        format!(
            "⏳ se borra en {}",
            format_clock(task.due.saturating_sub(now))
        )
    }
}
