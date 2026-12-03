#[cfg(any(target_os = "ios", test))]
mod game;
#[cfg(target_os = "ios")]
mod hud;
#[cfg(target_os = "ios")]
mod ios;
#[cfg(target_os = "ios")]
mod renderer;

#[cfg(target_os = "ios")]
pub use ios::rosenblatt_main;
