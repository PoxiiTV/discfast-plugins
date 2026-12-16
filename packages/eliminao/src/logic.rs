//! Lo que no toca al host: tiempos, prefijo, ámbitos y tareas. Se prueba en el PC.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

const SECOND: u64 = 1000;
const MINUTE: u64 = 60 * SECOND;
const HOUR: u64 = 60 * MINUTE;
const DAY: u64 = 24 * HOUR;
const UNITS: [(char, u64); 4] = [('d', DAY), ('h', HOUR), ('m', MINUTE), ('s', SECOND)];

pub const MIN_MS: u64 = 3 * SECOND;
pub const MAX_MS: u64 = 30 * DAY;

/// Reintentos de un borrado que no se ha confirmado antes de darlo por perdido.
pub const MAX_TRIES: u8 = 4;

/// "1h30m", "45s", "5min", "90" (segundos) → ms. "off" / "0" → 0.
/// `None` si no es válido o se sale de 3 s a 30 d.
pub fn parse_duration(input: &str) -> Option<u64> {
    let s: String = input
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_ascii_lowercase()
        .replace("min", "m");
    if s == "off" || s == "0" {
        return Some(0);
    }
    if !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()) {
        return in_range(s.parse::<u64>().ok()?.checked_mul(SECOND)?);
    }

    let (mut total, mut number) = (0u64, None::<u64>);
    for c in s.chars() {
        if let Some(digit) = c.to_digit(10) {
            number = Some(
                number
                    .unwrap_or(0)
                    .checked_mul(10)?
                    .checked_add(digit.into())?,
            );
        } else {
            let unit = UNITS.iter().find(|(u, _)| *u == c)?.1;
            total = total.checked_add(number.take()?.checked_mul(unit)?)?;
        }
    }
    if number.is_some() || total == 0 {
        return None;
    }
    in_range(total)
}

fn in_range(ms: u64) -> Option<u64> {
    (MIN_MS..=MAX_MS).contains(&ms).then_some(ms)
}

/// 90 000 → "1m30s", 3 600 000 → "1h".
pub fn format_duration(ms: u64) -> String {
    let mut rest = (ms + SECOND / 2) / SECOND * SECOND;
    let mut out = String::new();
    for (unit, size) in UNITS {
        let n = rest / size;
        if n > 0 {
            out += &format!("{n}{unit}");
        }
        rest -= n * size;
    }
    if out.is_empty() { "0s".into() } else { out }
}

/// Cuenta atrás: "4:32", "1:02:05", y pasado un día "2d 3h". Redondea hacia
/// arriba para no enseñar 0:00 antes de tiempo.
pub fn format_clock(ms: u64) -> String {
    let total = ms.div_ceil(SECOND);
    let (d, h, m, s) = (
        total / 86_400,
        total % 86_400 / 3600,
        total % 3600 / 60,
        total % 60,
    );
    if d > 0 {
        format!("{d}d {h}h")
    } else if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// "1m, 10s, nope, 1m" → [10 000, 60 000]: sin inválidos ni repetidos, ordenado.
pub fn parse_presets(list: &str) -> Vec<u64> {
    let mut values: Vec<u64> = list
        .split(',')
        .filter_map(parse_duration)
        .filter(|&ms| ms > 0)
        .collect();
    values.sort_unstable();
    values.dedup();
    values
}

/// "!t 30s hola" con prefijo "!t" → (30 000, "hola"); "!t off hola" → (0, "hola").
/// `None` sin prefijo, con un tiempo inválido o si quedaría un mensaje vacío.
pub fn match_prefix<'a>(
    content: &'a str,
    prefix: &str,
    has_attachments: bool,
) -> Option<(u64, &'a str)> {
    let prefix = prefix.trim();
    if prefix.is_empty() {
        return None;
    }
    let after = content
        .strip_prefix(prefix)?
        .strip_prefix(' ')?
        .trim_start();
    let end = after.find(char::is_whitespace).unwrap_or(after.len());
    let ms = parse_duration(&after[..end])?;
    let rest = after[end..].trim_start();
    (!rest.is_empty() || has_attachments).then_some((ms, rest))
}

/// La configuración de un ámbito.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Scope {
    pub enabled: bool,
    pub ms: u64,
    /// Se desactiva solo tras enviar un mensaje.
    pub once: bool,
}

impl Default for Scope {
    fn default() -> Self {
        Scope {
            enabled: false,
            ms: MINUTE,
            once: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScopeKind {
    Chat,
    Server,
    Global,
}

/// El servidor de una sala `discord:<servidor>:<canal>`; los MD (`@me`) no tienen.
pub fn server_of(room: &str) -> Option<&str> {
    let mut parts = room.strip_prefix("discord:")?.split(':');
    let server = parts.next()?;
    (server != "@me" && parts.next().is_some()).then_some(server)
}

/// Por chat, por servidor y global: gana el más concreto que tenga configuración.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Scopes {
    pub global: Scope,
    pub servers: BTreeMap<String, Scope>,
    pub chats: BTreeMap<String, Scope>,
}

impl Scopes {
    pub fn kind(&self, room: &str) -> ScopeKind {
        if self.chats.contains_key(room) {
            ScopeKind::Chat
        } else if server_of(room).is_some_and(|s| self.servers.contains_key(s)) {
            ScopeKind::Server
        } else {
            ScopeKind::Global
        }
    }

    /// La configuración que manda ahora mismo en la sala.
    pub fn get(&self, room: &str) -> Scope {
        match self.kind(room) {
            ScopeKind::Chat => self.chats[room],
            ScopeKind::Server => self.servers[server_of(room).unwrap_or_default()],
            ScopeKind::Global => self.global,
        }
    }

    /// La que manda en la sala, para cambiarla.
    pub fn get_mut(&mut self, room: &str) -> &mut Scope {
        match self.kind(room) {
            ScopeKind::Chat => self.chats.get_mut(room).expect("kind dijo chat"),
            ScopeKind::Server => {
                let server = server_of(room).unwrap_or_default();
                self.servers.get_mut(server).expect("kind dijo servidor")
            }
            ScopeKind::Global => &mut self.global,
        }
    }

    /// Cambia qué ámbito usa la sala. El nuevo parte del que estaba mandando, si no existía ya.
    pub fn set_kind(&mut self, room: &str, kind: ScopeKind) {
        let current = self.get(room);
        if kind == ScopeKind::Chat {
            self.chats.insert(room.to_owned(), current);
            return;
        }
        self.chats.remove(room);
        if let Some(server) = server_of(room) {
            if kind == ScopeKind::Server {
                self.servers.entry(server.to_owned()).or_insert(current);
            } else {
                self.servers.remove(server);
            }
        }
    }
}

/// Un borrado programado.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Task {
    pub message: String,
    pub room: String,
    /// Cuándo toca (volver a) intentarlo, en ms Unix.
    pub due: u64,
    /// Intentos ya hechos sin que llegue la confirmación del borrado.
    #[serde(default)]
    pub tries: u8,
    #[serde(default)]
    pub preview: String,
}

/// La tarea más urgente de las que ya tocan.
pub fn next_due(tasks: &[Task], now: u64) -> Option<usize> {
    tasks
        .iter()
        .enumerate()
        .filter(|(_, t)| t.due <= now)
        .min_by_key(|(_, t)| t.due)
        .map(|(i, _)| i)
}

/// Cuánto falta para el siguiente borrado, para armar un único temporizador.
pub fn wait_for_next(tasks: &[Task], now: u64) -> Option<u64> {
    tasks.iter().map(|t| t.due.saturating_sub(now)).min()
}

/// Cada cuánto refrescar la cuenta atrás: cada segundo si algo se borra en menos
/// de una hora, cada 30 s si no, y nada sin pendientes.
pub fn refresh_ms(tasks: &[Task], now: u64) -> Option<u64> {
    let soonest = wait_for_next(tasks, now)?;
    Some(if soonest <= HOUR { SECOND } else { 30 * SECOND })
}

/// Espera antes de comprobar si el intento `tries` (1, 2, 3…) borró de verdad: 30 s, 1 min, 2 min…
pub fn retry_ms(tries: u8) -> u64 {
    (30 * SECOND) << tries.saturating_sub(1).min(6)
}

/// El host dice cuánto esperar al rechazar por el límite de envíos:
/// "... it can send again in 4 seconds".
pub fn parse_wait(reason: &str) -> Option<u64> {
    let (_, after) = reason.rsplit_once(" in ")?;
    let seconds: u64 = after.split_whitespace().next()?.parse().ok()?;
    after.contains("second").then_some(seconds * SECOND)
}

/// Un mensaje que acaba de salir y todavía no tiene id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outgoing {
    pub room: String,
    pub body: String,
    pub at: u64,
    pub ms: u64,
}

/// Cuánto puede tardar en volver un envío (una subida de archivos es lenta).
pub const OUTGOING_TTL: u64 = 2 * MINUTE;

/// Empareja un mensaje propio recién creado con el envío del que sale: misma sala
/// y mismo texto, el más antiguo primero. Descarta los que caducaron.
pub fn claim(
    outgoing: &mut Vec<Outgoing>,
    room: &str,
    bodies: &[&str],
    now: u64,
) -> Option<Outgoing> {
    outgoing.retain(|o| now.saturating_sub(o.at) < OUTGOING_TTL);
    let i = outgoing.iter().position(|o| {
        o.room == room && bodies.iter().any(|b| normalize(b) == normalize(&o.body))
    })?;
    Some(outgoing.remove(i))
}

/// Un "@silent" delante no llega en el mensaje, y Discord recorta los espacios.
fn normalize(body: &str) -> &str {
    let body = body.trim();
    body.strip_prefix("@silent").map_or(body, str::trim_start)
}

/// Primeras palabras de un mensaje, para la lista de pendientes.
pub fn preview(body: &str, attachments: usize) -> String {
    const LEN: usize = 48;
    let body = body.trim();
    if body.is_empty() {
        return if attachments > 0 {
            "📎 Adjunto".into()
        } else {
            "Mensaje".into()
        };
    }
    let mut out: String = body.chars().take(LEN).collect();
    if body.chars().nth(LEN).is_some() {
        out.push('…');
    }
    out.replace('\n', " ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations() {
        assert_eq!(parse_duration("30s"), Some(30_000));
        assert_eq!(parse_duration("1h30m"), Some(5_400_000));
        assert_eq!(parse_duration(" 2H 15M "), Some(8_100_000));
        assert_eq!(parse_duration("2h30m"), Some(9_000_000));
        assert_eq!(parse_duration("5min"), Some(300_000));
        assert_eq!(parse_duration("45s"), Some(45_000));
        assert_eq!(parse_duration("90"), Some(90_000));
        assert_eq!(parse_duration("off"), Some(0));
        assert_eq!(parse_duration("0"), Some(0));
        assert_eq!(parse_duration("1s"), None, "por debajo del mínimo");
        assert_eq!(parse_duration("31d"), None, "por encima del máximo");
        assert_eq!(parse_duration("30d"), Some(MAX_MS));
        for bad in ["abc", "1x", "", "h", "5m3", "99999999999999999999d"] {
            assert_eq!(parse_duration(bad), None, "{bad}");
        }
    }

    #[test]
    fn formats() {
        assert_eq!(format_duration(90_000), "1m30s");
        assert_eq!(format_duration(3_600_000), "1h");
        assert_eq!(format_duration(86_400_000 + 7_200_000), "1d2h");
        assert_eq!(format_clock(272_000), "4:32");
        assert_eq!(format_clock(3_725_000), "1:02:05");
        assert_eq!(format_clock(2 * DAY + 3 * HOUR), "2d 3h");
        assert_eq!(format_clock(0), "0:00");
        assert_eq!(format_clock(400), "0:01");
    }

    #[test]
    fn presets() {
        assert_eq!(
            parse_presets("1m, 10s, nope, 1m, 30s"),
            [10_000, 30_000, 60_000]
        );
        assert_eq!(
            parse_presets("30s, 5m, 1h, 1d"),
            [30_000, 300_000, HOUR, DAY]
        );
        assert!(parse_presets("off, 0").is_empty());
    }

    #[test]
    fn prefix() {
        assert_eq!(
            match_prefix("!t 30s hola mundo", "!t", false),
            Some((30_000, "hola mundo"))
        );
        assert_eq!(
            match_prefix("!t 1h línea1\nlínea2", "!t", false),
            Some((HOUR, "línea1\nlínea2"))
        );
        assert_eq!(match_prefix("!t off hola", "!t", false), Some((0, "hola")));
        assert_eq!(
            match_prefix("!t 30s", "!t", true),
            Some((30_000, "")),
            "vale vacío con adjuntos"
        );
        assert_eq!(
            match_prefix("!t 30s", "!t", false),
            None,
            "no envía un mensaje vacío"
        );
        assert_eq!(
            match_prefix("!t hola", "!t", false),
            None,
            "tiempo inválido: se envía tal cual"
        );
        assert_eq!(match_prefix("!tonto 30s", "!t", false), None);
        assert_eq!(match_prefix("hola", "!t", false), None);
        assert_eq!(match_prefix("!t 30s hola", "", false), None);
        assert_eq!(match_prefix("!t 30s hola", "  ", false), None);
    }

    const CHAT: &str = "discord:1:10";
    const OTHER: &str = "discord:1:11";
    const DM: &str = "discord:@me:5";

    #[test]
    fn rooms_and_servers() {
        assert_eq!(server_of(CHAT), Some("1"));
        assert_eq!(server_of(DM), None);
        assert_eq!(server_of("room-1"), None);
    }

    #[test]
    fn the_most_specific_scope_wins() {
        let mut scopes = Scopes {
            global: Scope {
                enabled: true,
                ms: 5000,
                once: false,
            },
            ..Scopes::default()
        };
        assert_eq!(scopes.kind(CHAT), ScopeKind::Global);

        scopes.set_kind(CHAT, ScopeKind::Server);
        scopes.get_mut(CHAT).ms = 9000;
        assert_eq!(
            scopes.get(OTHER).ms,
            9000,
            "el servidor vale para todo el servidor"
        );
        assert_eq!(scopes.global.ms, 5000);

        scopes.set_kind(CHAT, ScopeKind::Chat);
        scopes.get_mut(CHAT).ms = 3000;
        assert_eq!(scopes.get(CHAT).ms, 3000);
        assert_eq!(scopes.get(OTHER).ms, 9000);
        assert_eq!(scopes.get(DM).ms, 5000);

        scopes.set_kind(CHAT, ScopeKind::Global);
        assert_eq!(scopes.kind(CHAT), ScopeKind::Global);
        assert_eq!(
            scopes.kind(OTHER),
            ScopeKind::Global,
            "Global quita también el del servidor"
        );
    }

    fn task(message: &str, due: u64) -> Task {
        Task {
            message: message.into(),
            room: CHAT.into(),
            due,
            tries: 0,
            preview: String::new(),
        }
    }

    #[test]
    fn the_nearest_due_goes_first() {
        let tasks = [task("a", 50), task("b", 20), task("c", 900)];
        assert_eq!(next_due(&tasks, 100), Some(1));
        assert_eq!(next_due(&tasks, 10), None);
        assert_eq!(wait_for_next(&tasks, 10), Some(10));
        assert_eq!(wait_for_next(&tasks, 100), Some(0), "lo vencido toca ya");
        assert_eq!(wait_for_next(&[], 0), None);
    }

    #[test]
    fn refresh_follows_the_nearest() {
        assert_eq!(refresh_ms(&[], 0), None);
        assert_eq!(refresh_ms(&[task("a", HOUR)], 0), Some(SECOND));
        assert_eq!(refresh_ms(&[task("a", 2 * HOUR)], 0), Some(30 * SECOND));
    }

    #[test]
    fn retries_back_off() {
        assert_eq!(retry_ms(1), 30_000);
        assert_eq!(retry_ms(2), 60_000);
        assert_eq!(retry_ms(3), 120_000);
    }

    #[test]
    fn the_host_says_how_long_to_wait() {
        let reason = "io.github.poxiitv.eliminao has already sent 5 messages in 10 seconds; it can send again in 4 seconds";
        assert_eq!(parse_wait(reason), Some(4000));
        assert_eq!(
            parse_wait("is sending more than 5 messages in 10 seconds"),
            Some(10_000)
        );
        assert_eq!(parse_wait("missing capability"), None);
    }

    #[test]
    fn a_sent_message_meets_its_draft() {
        let out = |room: &str, body: &str, at| Outgoing {
            room: room.into(),
            body: body.into(),
            at,
            ms: 1,
        };
        let mut pending = vec![
            out(CHAT, "hola", 0),
            out(CHAT, "@silent  adiós ", 10),
            out(OTHER, "hola", 20),
        ];
        assert_eq!(
            claim(&mut pending, OTHER, &["hola"], 30).map(|o| o.at),
            Some(20)
        );
        assert_eq!(
            claim(&mut pending, CHAT, &["otra cosa", "adiós"], 30).map(|o| o.at),
            Some(10)
        );
        assert_eq!(
            claim(&mut pending, CHAT, &["hola"], 30 + OUTGOING_TTL),
            None,
            "caducado"
        );
        assert!(pending.is_empty());
    }

    #[test]
    fn previews() {
        assert_eq!(preview(" hola\nmundo ", 0), "hola mundo");
        assert_eq!(preview("", 2), "📎 Adjunto");
        assert_eq!(preview(&"a".repeat(60), 0).chars().count(), 49);
    }
}
