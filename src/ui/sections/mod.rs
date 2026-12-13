//! Các khối chức năng của cửa sổ chính. Mỗi khối là một view GPUI riêng, tự quan sát Store.

mod account;
mod connections;
mod server;
mod share;

pub use account::AccountSection;
pub use connections::ConnectionsSection;
pub use server::ServerSection;
pub use share::ShareSection;
