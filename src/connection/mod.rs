pub mod l4;
pub mod l7;

pub use l4::L4;
pub use l7::L7;

pub enum LBMode {
    Transport(L4),
    Application(L7),
}
