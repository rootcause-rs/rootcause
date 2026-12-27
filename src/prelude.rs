//! Commonly used items, imported with `use rootcause::prelude::*;`.
//!
//! - [`Report`], and the macros [`report!`], [`bail!`] and [`report_attachment!`]
//! - [`ResultExt`] and [`IteratorExt`], which add methods to `Result` and iterators
//! - [`IntoRootcause`], which converts errors from other libraries
//! - The modules [`handlers`] and [`markers`]
//!
//! [`OptionExt`](crate::option_ext::OptionExt) is not included.

pub use crate::{
    Report, bail, compat::IntoRootcause, handlers, iterator_ext::IteratorExt, markers, report,
    report_attachment, result_ext::ResultExt,
};
