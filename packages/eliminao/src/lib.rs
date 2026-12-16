//! Eliminao para DiscFast: mensajes temporales que se borran solos.

// La lógica pura compila también en el PC, donde corren sus tests; el resto solo
// tiene sentido dentro de una instancia WebAssembly.
pub mod logic;
#[cfg(target_arch = "wasm32")]
mod plugin;
#[cfg(target_arch = "wasm32")]
mod view;
