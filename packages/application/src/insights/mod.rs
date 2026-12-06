mod compute;
mod figures;
mod library;

pub use figures::{Day, Insights, Share};

#[cfg_attr(feature = "fakes", visibility::make(pub))]
pub(crate) use compute::compute;
#[cfg(feature = "fakes")]
pub use compute::date;
