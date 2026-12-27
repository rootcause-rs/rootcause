use crate::{markers, prelude::Report, report_collection::ReportCollection};

/// Types that can be converted into a [`Report`].
///
/// This is the bound used by most methods of
/// [`ResultExt`](crate::result_ext::ResultExt). The `context` methods use
/// [`IntoReportCollection`] instead. To create a report yourself, use
/// [`report!`](crate::report!).
///
/// It is implemented for:
///
/// - All `'static` types that implement [`Error`](core::error::Error). To
///   convert to a [`SendSync`](markers::SendSync) report, they must also be
///   `Send + Sync`. This creates a new report, which runs the [report creation
///   hooks](crate::hooks::report_creation) and records the location of the
///   caller.
/// - [`Report`]. This returns the report unchanged, or converts a
///   [`SendSync`](markers::SendSync) report to a [`Local`](markers::Local) one.
///
/// # Examples
///
/// Accepting both errors and reports in your own function:
///
/// ```
/// use std::num::ParseIntError;
///
/// use rootcause::{IntoReport, prelude::*};
///
/// fn error_message<E>(error: E) -> String
/// where
///     E: IntoReport<markers::SendSync>,
/// {
///     let report: Report<E::Context, E::Ownership> = error.into_report();
///     report.format_current_context().to_string()
/// }
///
/// let error: ParseIntError = "http".parse::<u16>().unwrap_err();
/// assert_eq!(error_message(error), "invalid digit found in string");
/// assert_eq!(error_message(report!("Invalid port")), "Invalid port");
/// ```
pub trait IntoReport<T> {
    /// The context type of the resulting report.
    type Context: ?Sized + 'static;

    /// The ownership marker of the resulting report.
    type Ownership: 'static;

    /// Converts `self` into a [`Report`].
    ///
    /// # Examples
    ///
    /// ```
    /// use rootcause::{IntoReport, prelude::*};
    ///
    /// let report: Report = report!("Invalid port");
    /// // `Local` reports can be created from `SendSync` ones
    /// let local: Report<markers::Dynamic, markers::Mutable, markers::Local> = report.into_report();
    /// assert_eq!(local.format_current_context().to_string(), "Invalid port");
    /// ```
    #[track_caller]
    #[must_use]
    fn into_report(self) -> Report<Self::Context, Self::Ownership, T>;
}

impl<C: ?Sized, O> IntoReport<markers::SendSync> for Report<C, O, markers::SendSync> {
    type Context = C;
    type Ownership = O;

    #[inline(always)]
    fn into_report(self) -> Report<Self::Context, Self::Ownership, markers::SendSync> {
        self
    }
}

impl<C: ?Sized, O, T> IntoReport<markers::Local> for Report<C, O, T> {
    type Context = C;
    type Ownership = O;

    #[inline(always)]
    fn into_report(self) -> Report<Self::Context, Self::Ownership, markers::Local> {
        self.into_local()
    }
}

impl<C: Sized + 'static, T> IntoReport<T> for C
where
    C: markers::ObjectMarkerFor<T> + core::error::Error,
{
    type Context = C;
    type Ownership = markers::Mutable;

    #[inline(always)]
    fn into_report(self) -> Report<C, markers::Mutable, T> {
        Report::new(self)
    }
}

/// Types that can be converted into a [`ReportCollection`].
///
/// This is the bound used by [`context`](crate::result_ext::ResultExt::context)
/// and its `_with` and `_custom` variants. To create a collection yourself, use
/// [`collect_reports`](crate::prelude::IteratorExt::collect_reports) or
/// [`ReportCollection::new`].
///
/// It is implemented for [`ReportCollection`], and for errors and reports,
/// which are converted to a collection with a single report.
///
/// # Examples
///
/// Accepting both a single error and several errors in your own function:
///
/// ```
/// use rootcause::{IntoReportCollection, prelude::*, report_collection::ReportCollection};
///
/// fn count_errors<E>(errors: E) -> usize
/// where
///     E: IntoReportCollection<markers::SendSync>,
/// {
///     errors.into_report_collection().len()
/// }
///
/// let report: Report = report!("Invalid port");
/// assert_eq!(count_errors(report), 1);
///
/// let reports: ReportCollection = [report!("Invalid host"), report!("Invalid port")]
///     .into_iter()
///     .collect();
/// assert_eq!(count_errors(reports), 2);
/// ```
pub trait IntoReportCollection<T> {
    /// The context type of the resulting report collection.
    type Context: ?Sized + 'static;

    /// Converts `self` into a [`ReportCollection`].
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[track_caller]
    #[must_use]
    fn into_report_collection(self) -> ReportCollection<Self::Context, T>;
}

impl<C, O> IntoReportCollection<markers::SendSync> for Report<C, O, markers::SendSync>
where
    C: ?Sized,
    O: markers::ReportOwnershipMarker,
{
    type Context = C;

    #[inline(always)]
    fn into_report_collection(self) -> ReportCollection<Self::Context, markers::SendSync> {
        core::iter::once(self).collect()
    }
}

impl<C, O, T> IntoReportCollection<markers::Local> for Report<C, O, T>
where
    C: ?Sized,
    O: markers::ReportOwnershipMarker,
{
    type Context = C;

    #[inline(always)]
    fn into_report_collection(self) -> ReportCollection<Self::Context, markers::Local> {
        core::iter::once(self.into_local()).collect()
    }
}

impl<C> IntoReportCollection<markers::SendSync> for ReportCollection<C, markers::SendSync>
where
    C: ?Sized,
{
    type Context = C;

    #[inline(always)]
    fn into_report_collection(self) -> ReportCollection<Self::Context, markers::SendSync> {
        self
    }
}

impl<C, T> IntoReportCollection<markers::Local> for ReportCollection<C, T>
where
    C: ?Sized,
{
    type Context = C;

    #[inline(always)]
    fn into_report_collection(self) -> ReportCollection<Self::Context, markers::Local> {
        self.into_local()
    }
}

impl<C, T> IntoReportCollection<T> for C
where
    C: markers::ObjectMarkerFor<T> + core::error::Error,
{
    type Context = C;

    #[inline(always)]
    fn into_report_collection(self) -> ReportCollection<C, T> {
        core::iter::once(Report::new(self)).collect()
    }
}
