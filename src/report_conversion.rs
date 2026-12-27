use crate::{
    markers::{Mutable, ObjectMarkerFor},
    prelude::Report,
};

/// Defines how a [`Report`] with the context `C` becomes a report with your own
/// error type.
///
/// Implement this for your error type, and then use
/// [`ResultExt::context_to`](crate::result_ext::ResultExt::context_to) or
/// [`Report::context_to`](crate::Report::context_to) wherever you need the
/// conversion. If you only need it in one place, it is simpler to use
/// [`context`](crate::Report::context) or
/// [`context_transform`](crate::Report::context_transform) directly.
///
/// Those two methods are also what you normally use inside of the impl:
///
/// - [`context`](crate::Report::context) keeps the original error as a child of
///   the new one.
/// - [`context_transform`](crate::Report::context_transform) replaces the
///   original error. Use it if your error type contains the original one, so
///   that it is not shown twice.
///
/// See [`examples/context_methods.rs`] for a comparison of these methods, and
/// [`examples/thiserror_interop.rs`] for how to use this trait together with
/// `thiserror`.
///
/// [`examples/context_methods.rs`]: https://github.com/rootcause-rs/rootcause/blob/main/examples/context_methods.rs
/// [`examples/thiserror_interop.rs`]: https://github.com/rootcause-rs/rootcause/blob/main/examples/thiserror_interop.rs
///
/// # Examples
///
/// ```
/// use std::num::ParseIntError;
///
/// use rootcause::{ReportConversion, prelude::*};
///
/// #[derive(Debug)]
/// enum AppError {
///     InvalidNumber(ParseIntError),
/// }
/// # impl std::fmt::Display for AppError {
/// #     fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
/// #         let AppError::InvalidNumber(error) = self;
/// #         write!(f, "invalid number: {error}")
/// #     }
/// # }
///
/// // Being generic over `T` makes this work for both `SendSync` and `Local` reports
/// impl<T> ReportConversion<ParseIntError, markers::Mutable, T> for AppError
/// where
///     AppError: markers::ObjectMarkerFor<T>,
/// {
///     fn convert_report(
///         report: Report<ParseIntError, markers::Mutable, T>,
///     ) -> Report<Self, markers::Mutable, T> {
///         // `AppError` contains the original error, so we do not need a new level
///         report.context_transform(AppError::InvalidNumber)
///     }
/// }
///
/// fn parse_port(input: &str) -> Result<u16, Report<AppError>> {
///     let port: u16 = input.parse().context_to()?;
///     Ok(port)
/// }
///
/// let report: Report<AppError> = parse_port("http").unwrap_err();
/// assert!(matches!(report.current_context(), AppError::InvalidNumber(_)));
/// assert!(report.children().is_empty());
/// ```
pub trait ReportConversion<C: ?Sized, O, T>: ObjectMarkerFor<T> {
    /// Converts the report.
    ///
    /// You normally call this through
    /// [`context_to`](crate::result_ext::ResultExt::context_to).
    ///
    /// # Examples
    ///
    /// ```
    /// use std::num::ParseIntError;
    ///
    /// use rootcause::{ReportConversion, prelude::*};
    ///
    /// #[derive(Debug)]
    /// enum AppError {
    ///     InvalidNumber(ParseIntError),
    /// }
    /// # impl std::fmt::Display for AppError {
    /// #     fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    /// #         let AppError::InvalidNumber(error) = self;
    /// #         write!(f, "invalid number: {error}")
    /// #     }
    /// # }
    /// # impl<T> ReportConversion<ParseIntError, markers::Mutable, T> for AppError
    /// # where
    /// #     AppError: markers::ObjectMarkerFor<T>,
    /// # {
    /// #     fn convert_report(
    /// #         report: Report<ParseIntError, markers::Mutable, T>,
    /// #     ) -> Report<Self, markers::Mutable, T> {
    /// #         report.context_transform(AppError::InvalidNumber)
    /// #     }
    /// # }
    ///
    /// let report: Report<ParseIntError> = report!("http".parse::<u16>().unwrap_err());
    /// // The same as `report.context_to::<AppError>()`
    /// let report: Report<AppError> = AppError::convert_report(report);
    /// assert!(matches!(report.current_context(), AppError::InvalidNumber(_)));
    /// ```
    #[track_caller]
    fn convert_report(report: Report<C, O, T>) -> Report<Self, Mutable, T>;
}
