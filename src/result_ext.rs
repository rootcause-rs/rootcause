use rootcause_internals::handlers;

use crate::{
    IntoReport, Report, ReportConversion,
    into_report::IntoReportCollection,
    markers::{Local, Mutable, SendSync},
};

/// Extension methods for adding information to the error of a [`Result`].
///
/// All methods return an `Ok` value unchanged. For an `Err`, they first convert
/// the error into a [`Report`], unless it already is one, and then add to that
/// report. Creating a report records the location of the caller. The
/// [`context`] methods also accept a [`ReportCollection`].
///
/// # Which method to use
///
/// - [`context`] creates a new report that describes what you were trying to
///   do, with the original error as its child. This is the most common choice.
/// - [`attach`] adds details to the existing report, such as the input that
///   caused the error.
/// - [`context_transform`] replaces the context of the existing report. Use it
///   to convert a library's error into your own error type.
/// - [`context_to`] also converts to your own error type, but the conversion is
///   a [`ReportConversion`] impl that you write once, instead of a closure at
///   each call.
/// - [`into_report`] only converts the error.
///
/// Most of these have variants, which can be combined:
///
/// - `*_with` takes a closure that is only called for an `Err`. Use it when
///   creating the value is not free, for example if it uses [`format!`].
/// - `*_custom` takes a [handler](crate::handlers) that decides how the value
///   is formatted. You can write your own, or use [`handlers::Debug`] for types
///   that do not implement `Display`. [`handlers::Debug`] only shows the value
///   when the report is formatted with `{:?}`. With `{}`, it shows the name of
///   the type.
/// - `local_*` returns a [`Local`] report, which can contain values that are
///   not `Send + Sync`, but cannot be sent to another thread.
///
/// See [`examples/context_methods.rs`] for a longer comparison.
///
/// # Examples
///
/// ```
/// use rootcause::prelude::*;
///
/// fn parse_port(input: &str) -> Result<u16, Report> {
///     let port: u16 = input
///         .parse()
///         .attach_with(|| format!("input: {input:?}"))
///         .context("Invalid port")?;
///     Ok(port)
/// }
///
/// let report: Report = parse_port("http").unwrap_err();
/// println!("{report}");
/// # let output = report.to_string();
/// # let lines: Vec<&str> = output.lines().filter(|line| !line.contains(".rs:")).collect();
/// # assert_eq!(lines, [
/// #     "",
/// #     " ● Invalid port",
/// #     " │",
/// #     " ● invalid digit found in string",
/// #     " ╰ input: \"http\"",
/// # ]);
/// ```
///
/// This prints:
///
/// ```text
///  ● Invalid port
///  ├ src/main.rs:7
///  │
///  ● invalid digit found in string
///  ├ src/main.rs:6
///  ╰ input: "http"
/// ```
///
/// [`context`]: ResultExt::context
/// [`attach`]: ResultExt::attach
/// [`context_transform`]: ResultExt::context_transform
/// [`context_to`]: ResultExt::context_to
/// [`into_report`]: ResultExt::into_report
/// [`handlers::Debug`]: struct@crate::handlers::Debug
/// [`ReportCollection`]: crate::report_collection::ReportCollection
/// [`examples/context_methods.rs`]: https://github.com/rootcause-rs/rootcause/blob/main/examples/context_methods.rs
pub trait ResultExt<V, E> {
    /// Converts the error into a [`Report`] without adding anything to it.
    ///
    /// The `?` operator does the same conversion. Use this method to return or
    /// store the `Result` itself.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::num::{IntErrorKind, ParseIntError};
    ///
    /// use rootcause::prelude::*;
    ///
    /// fn parse_port(input: &str) -> Result<u16, Report<ParseIntError>> {
    ///     input.parse().into_report()
    /// }
    ///
    /// let report: Report<ParseIntError> = parse_port("").unwrap_err();
    /// // The caller still has access to the original error
    /// assert_eq!(report.current_context().kind(), &IntErrorKind::Empty);
    /// ```
    #[track_caller]
    fn into_report(self) -> Result<V, Report<E::Context, E::Ownership, SendSync>>
    where
        E: IntoReport<SendSync>;

    /// Creates a new report with the given context, and adds the original error
    /// as its child.
    ///
    /// If the error is a [`ReportCollection`], all of its reports become
    /// children.
    ///
    /// # Examples
    ///
    /// ```
    /// use rootcause::prelude::*;
    ///
    /// fn parse_port(input: &str) -> Result<u16, Report<&'static str>> {
    ///     input.parse().context("Invalid port")
    /// }
    ///
    /// let report: Report<&'static str> = parse_port("http").unwrap_err();
    /// assert_eq!(report.current_context(), &"Invalid port");
    /// assert_eq!(report.children().len(), 1);
    /// ```
    ///
    /// [`ReportCollection`]: crate::report_collection::ReportCollection
    #[track_caller]
    fn context<C>(self, context: C) -> Result<V, Report<C, Mutable, SendSync>>
    where
        E: IntoReportCollection<SendSync>,
        C: Send + Sync + core::fmt::Display + core::fmt::Debug;

    /// Like [`context`](ResultExt::context), but only creates the context if
    /// there is an error.
    ///
    /// # Examples
    ///
    /// ```
    /// use rootcause::prelude::*;
    ///
    /// # fn parse_ports(lines: &[&str]) -> Result<Vec<u16>, Report> {
    /// # let mut ports = Vec::new();
    /// for (index, line) in lines.iter().enumerate() {
    ///     // The message is only formatted for lines that fail to parse
    ///     let port: u16 = line
    ///         .parse()
    ///         .context_with(|| format!("Invalid port on line {}", index + 1))?;
    ///     ports.push(port);
    /// }
    /// # Ok(ports)
    /// # }
    /// # let report: Report = parse_ports(&["80", "443", "http"]).unwrap_err();
    /// # assert_eq!(report.format_current_context().to_string(), "Invalid port on line 3");
    /// ```
    #[track_caller]
    fn context_with<C, F>(self, context: F) -> Result<V, Report<C, Mutable, SendSync>>
    where
        E: IntoReportCollection<SendSync>,
        F: FnOnce() -> C,
        C: Send + Sync + core::fmt::Display + core::fmt::Debug;

    /// Like [`context`](ResultExt::context), but uses the handler `H` to format
    /// the context.
    ///
    /// # Examples
    ///
    /// Using a context that does not implement `Display`:
    ///
    /// ```
    /// use rootcause::prelude::*;
    ///
    /// #[derive(Debug, PartialEq)]
    /// enum Step {
    ///     ParsePort,
    ///     Connect,
    /// }
    ///
    /// let result: Result<u16, Report<Step>> = "http"
    ///     .parse::<u16>()
    ///     .context_custom::<handlers::Debug, _>(Step::ParsePort);
    ///
    /// let report: Report<Step> = result.unwrap_err();
    /// // The caller can check which step failed
    /// assert_eq!(report.current_context(), &Step::ParsePort);
    /// assert!(format!("{report:?}").contains("ParsePort"));
    /// ```
    #[track_caller]
    fn context_custom<H, C>(self, context: C) -> Result<V, Report<C, Mutable, SendSync>>
    where
        E: IntoReportCollection<SendSync>,
        C: Send + Sync,
        H: handlers::ContextHandler<C>;

    /// Like [`context_custom`](ResultExt::context_custom), but only creates the
    /// context if there is an error.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[track_caller]
    fn context_custom_with<H, C, F>(self, context: F) -> Result<V, Report<C, Mutable, SendSync>>
    where
        E: IntoReportCollection<SendSync>,
        F: FnOnce() -> C,
        C: Send + Sync,
        H: handlers::ContextHandler<C>;

    /// Converts the context to `C` with its [`ReportConversion`] impl.
    ///
    /// The impl also decides whether the original error is kept as a child.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::num::ParseIntError;
    ///
    /// use rootcause::{ReportConversion, prelude::*};
    ///
    /// #[derive(Debug, PartialEq)]
    /// enum AppError {
    ///     InvalidNumber,
    /// }
    /// # impl std::fmt::Display for AppError {
    /// #     fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    /// #         write!(f, "invalid number")
    /// #     }
    /// # }
    ///
    /// impl<O, T> ReportConversion<ParseIntError, O, T> for AppError
    /// where
    ///     AppError: markers::ObjectMarkerFor<T>,
    /// {
    ///     fn convert_report(
    ///         report: Report<ParseIntError, O, T>,
    ///     ) -> Report<Self, markers::Mutable, T> {
    ///         report.context(AppError::InvalidNumber)
    ///     }
    /// }
    ///
    /// fn parse_size(width: &str, height: &str) -> Result<(u32, u32), Report<AppError>> {
    ///     Ok((width.parse().context_to()?, height.parse().context_to()?))
    /// }
    ///
    /// let report: Report<AppError> = parse_size("640", "48O").unwrap_err();
    /// assert_eq!(report.current_context(), &AppError::InvalidNumber);
    /// ```
    ///
    /// [`examples/thiserror_interop.rs`] shows how to use this together with
    /// `thiserror`.
    ///
    /// [`examples/thiserror_interop.rs`]: https://github.com/rootcause-rs/rootcause/blob/main/examples/thiserror_interop.rs
    #[track_caller]
    fn context_to<C>(self) -> Result<V, Report<C, Mutable, SendSync>>
    where
        E: IntoReport<SendSync>,
        C: ReportConversion<E::Context, E::Ownership, SendSync>;

    /// Replaces the context by applying a function to it.
    ///
    /// The attachments, children and location of the report are preserved. The
    /// [`source`](core::error::Error::source) of the new context is not shown
    /// in the report, so its `Display` output should include the original
    /// error.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::num::ParseIntError;
    ///
    /// use rootcause::prelude::*;
    ///
    /// #[derive(Debug)]
    /// enum AppError {
    ///     InvalidPort(ParseIntError),
    /// }
    /// # impl std::fmt::Display for AppError {
    /// #     fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    /// #         let AppError::InvalidPort(error) = self;
    /// #         write!(f, "invalid port: {error}")
    /// #     }
    /// # }
    ///
    /// fn parse_port(input: &str) -> Result<u16, Report<AppError>> {
    ///     input.parse().context_transform(AppError::InvalidPort)
    /// }
    ///
    /// let report: Report<AppError> = parse_port("http").unwrap_err();
    /// assert_eq!(
    ///     report.format_current_context().to_string(),
    ///     "invalid port: invalid digit found in string"
    /// );
    /// assert!(report.children().is_empty());
    /// ```
    #[track_caller]
    fn context_transform<C, F>(self, f: F) -> Result<V, Report<C, Mutable, SendSync>>
    where
        E: IntoReport<SendSync, Ownership = Mutable>,
        E::Context: Sized,
        F: FnOnce(E::Context) -> C,
        C: Send + Sync + core::fmt::Display + core::fmt::Debug;

    /// Adds an attachment to the error.
    ///
    /// # Examples
    ///
    /// ```
    /// use rootcause::prelude::*;
    ///
    /// # fn parse_port(input: &str) -> Result<u16, Report> {
    /// let port: u16 = input
    ///     .parse()
    ///     .attach("Ports are numbers between 0 and 65535")?;
    /// # Ok(port)
    /// # }
    /// # let output = parse_port("http").unwrap_err().to_string();
    /// # assert!(output.contains("● invalid digit found in string"));
    /// # assert!(output.contains("╰ Ports are numbers between 0 and 65535"));
    /// ```
    #[track_caller]
    fn attach<A>(self, attachment: A) -> Result<V, Report<E::Context, Mutable, SendSync>>
    where
        E: IntoReport<SendSync, Ownership = Mutable>,
        A: 'static + Send + Sync + core::fmt::Display + core::fmt::Debug;

    /// Like [`attach`](ResultExt::attach), but only creates the attachment if
    /// there is an error.
    ///
    /// # Examples
    ///
    /// ```
    /// use rootcause::prelude::*;
    ///
    /// # fn parse_port(input: &str) -> Result<u16, Report> {
    /// // The original error does not say what the input was
    /// let port: u16 = input
    ///     .parse()
    ///     .attach_with(|| format!("input: {input:?}"))?;
    /// # Ok(port)
    /// # }
    /// # assert!(parse_port("http").unwrap_err().to_string().contains("╰ input: \"http\""));
    /// ```
    #[track_caller]
    fn attach_with<A, F>(self, attachment: F) -> Result<V, Report<E::Context, Mutable, SendSync>>
    where
        E: IntoReport<SendSync, Ownership = Mutable>,
        F: FnOnce() -> A,
        A: 'static + Send + Sync + core::fmt::Display + core::fmt::Debug;

    /// Like [`attach`](ResultExt::attach), but uses the handler `H` to format
    /// the attachment.
    ///
    /// # Examples
    ///
    /// Showing binary data as hexadecimal:
    ///
    /// ```
    /// use std::fmt;
    ///
    /// use rootcause::{handlers::AttachmentHandler, prelude::*};
    ///
    /// struct Hex;
    ///
    /// impl AttachmentHandler<[u8; 4]> for Hex {
    ///     fn display(value: &[u8; 4], f: &mut fmt::Formatter<'_>) -> fmt::Result {
    ///         value.iter().try_for_each(|byte| write!(f, "{byte:02x}"))
    ///     }
    ///
    ///     fn debug(value: &[u8; 4], f: &mut fmt::Formatter<'_>) -> fmt::Result {
    ///         Self::display(value, f)
    ///     }
    /// }
    ///
    /// fn parse_name(bytes: [u8; 4]) -> Result<String, Report> {
    ///     let name: &str = std::str::from_utf8(&bytes).attach_custom::<Hex, _>(bytes)?;
    ///     Ok(name.to_string())
    /// }
    ///
    /// let report: Report = parse_name([0xde, 0xad, 0xbe, 0xef]).unwrap_err();
    /// assert!(report.to_string().contains("╰ deadbeef"));
    /// ```
    #[track_caller]
    fn attach_custom<H, A>(self, attachment: A) -> Result<V, Report<E::Context, Mutable, SendSync>>
    where
        E: IntoReport<SendSync, Ownership = Mutable>,
        A: 'static + Send + Sync,
        H: handlers::AttachmentHandler<A>;

    /// Like [`attach_custom`](ResultExt::attach_custom), but only creates the
    /// attachment if there is an error.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[track_caller]
    fn attach_custom_with<H, A, F>(
        self,
        attachment: F,
    ) -> Result<V, Report<E::Context, Mutable, SendSync>>
    where
        E: IntoReport<SendSync, Ownership = Mutable>,
        F: FnOnce() -> A,
        A: 'static + Send + Sync,
        H: handlers::AttachmentHandler<A>;

    /// Like [`into_report`](ResultExt::into_report), but also works for errors
    /// that are not `Send + Sync`.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[track_caller]
    fn local_into_report(self) -> Result<V, Report<E::Context, E::Ownership, Local>>
    where
        E: IntoReport<Local>;

    /// Like [`context`](ResultExt::context), but also works for errors and
    /// contexts that are not `Send + Sync`.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[track_caller]
    fn local_context<C>(self, context: C) -> Result<V, Report<C, Mutable, Local>>
    where
        E: IntoReportCollection<Local>,
        C: core::fmt::Display + core::fmt::Debug;

    /// Like [`context_with`](ResultExt::context_with), but also works for
    /// errors and contexts that are not `Send + Sync`.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[track_caller]
    fn local_context_with<C, F>(self, context: F) -> Result<V, Report<C, Mutable, Local>>
    where
        E: IntoReportCollection<Local>,
        F: FnOnce() -> C,
        C: core::fmt::Display + core::fmt::Debug;

    /// Like [`context_custom`](ResultExt::context_custom), but also works for
    /// errors and contexts that are not `Send + Sync`.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[track_caller]
    fn local_context_custom<H, C>(self, context: C) -> Result<V, Report<C, Mutable, Local>>
    where
        E: IntoReportCollection<Local>,
        H: handlers::ContextHandler<C>;

    /// Like [`context_custom_with`](ResultExt::context_custom_with), but also
    /// works for errors and contexts that are not `Send + Sync`.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[track_caller]
    fn local_context_custom_with<H, C, F>(self, context: F) -> Result<V, Report<C, Mutable, Local>>
    where
        E: IntoReportCollection<Local>,
        F: FnOnce() -> C,
        H: handlers::ContextHandler<C>;

    /// Like [`context_to`](ResultExt::context_to), but also works for errors
    /// and contexts that are not `Send + Sync`.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[track_caller]
    fn local_context_to<C>(self) -> Result<V, Report<C, Mutable, Local>>
    where
        E: IntoReport<Local>,
        C: ReportConversion<E::Context, E::Ownership, Local>;

    /// Like [`context_transform`](ResultExt::context_transform), but also works
    /// for errors and contexts that are not `Send + Sync`.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[track_caller]
    fn local_context_transform<C, F>(self, f: F) -> Result<V, Report<C, Mutable, Local>>
    where
        E: IntoReport<Local, Ownership = Mutable>,
        E::Context: Sized,
        F: FnOnce(E::Context) -> C,
        C: core::fmt::Display + core::fmt::Debug;

    /// Like [`attach`](ResultExt::attach), but also works for errors and
    /// attachments that are not `Send + Sync`.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[track_caller]
    fn local_attach<A>(self, attachment: A) -> Result<V, Report<E::Context, Mutable, Local>>
    where
        E: IntoReport<Local, Ownership = Mutable>,
        A: 'static + core::fmt::Display + core::fmt::Debug;

    /// Like [`attach_with`](ResultExt::attach_with), but also works for errors
    /// and attachments that are not `Send + Sync`.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[track_caller]
    fn local_attach_with<A, F>(
        self,
        attachment: F,
    ) -> Result<V, Report<E::Context, Mutable, Local>>
    where
        E: IntoReport<Local, Ownership = Mutable>,
        F: FnOnce() -> A,
        A: 'static + core::fmt::Display + core::fmt::Debug;

    /// Like [`attach_custom`](ResultExt::attach_custom), but also works for
    /// errors and attachments that are not `Send + Sync`.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[track_caller]
    fn local_attach_custom<H, A>(
        self,
        attachment: A,
    ) -> Result<V, Report<E::Context, Mutable, Local>>
    where
        A: 'static,
        E: IntoReport<Local, Ownership = Mutable>,
        H: handlers::AttachmentHandler<A>;

    /// Like [`attach_custom_with`](ResultExt::attach_custom_with), but also
    /// works for errors and attachments that are not `Send + Sync`.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[track_caller]
    fn local_attach_custom_with<H, A, F>(
        self,
        attachment: F,
    ) -> Result<V, Report<E::Context, Mutable, Local>>
    where
        A: 'static,
        E: IntoReport<Local, Ownership = Mutable>,
        F: FnOnce() -> A,
        H: handlers::AttachmentHandler<A>;
}

impl<V, E> ResultExt<V, E> for Result<V, E> {
    #[inline]
    fn into_report(self) -> Result<V, Report<E::Context, E::Ownership, SendSync>>
    where
        E: IntoReport<SendSync>,
    {
        match self {
            Ok(v) => Ok(v),
            Err(e) => Err(e.into_report()),
        }
    }

    #[inline]
    fn context<C>(self, context: C) -> Result<V, Report<C, Mutable, SendSync>>
    where
        E: IntoReportCollection<SendSync>,
        C: Send + Sync + core::fmt::Display + core::fmt::Debug,
    {
        match self {
            Ok(v) => Ok(v),
            Err(e) => Err(e.into_report_collection().context(context)),
        }
    }

    #[inline]
    fn context_with<C, F>(self, context: F) -> Result<V, Report<C, Mutable, SendSync>>
    where
        E: IntoReportCollection<SendSync>,
        F: FnOnce() -> C,
        C: Send + Sync + core::fmt::Display + core::fmt::Debug,
    {
        match self {
            Ok(v) => Ok(v),
            Err(e) => Err(e.into_report_collection().context(context())),
        }
    }

    #[inline]
    fn context_custom<H, C>(self, context: C) -> Result<V, Report<C, Mutable, SendSync>>
    where
        E: IntoReportCollection<SendSync>,
        C: Send + Sync,
        H: handlers::ContextHandler<C>,
    {
        match self {
            Ok(v) => Ok(v),
            Err(e) => Err(e.into_report_collection().context_custom::<H, _>(context)),
        }
    }

    #[inline]
    fn context_custom_with<H, C, F>(self, context: F) -> Result<V, Report<C, Mutable, SendSync>>
    where
        E: IntoReportCollection<SendSync>,
        F: FnOnce() -> C,
        C: Send + Sync,
        H: handlers::ContextHandler<C>,
    {
        match self {
            Ok(v) => Ok(v),
            Err(e) => Err(e.into_report_collection().context_custom::<H, _>(context())),
        }
    }

    #[inline]
    fn context_to<C>(self) -> Result<V, Report<C, Mutable, SendSync>>
    where
        E: IntoReport<SendSync>,
        C: ReportConversion<E::Context, E::Ownership, SendSync>,
    {
        match self {
            Ok(v) => Ok(v),
            Err(e) => Err(e.into_report().context_to()),
        }
    }

    #[inline]
    fn context_transform<C, F>(self, f: F) -> Result<V, Report<C, Mutable, SendSync>>
    where
        E: IntoReport<SendSync, Ownership = Mutable>,
        E::Context: Sized,
        F: FnOnce(E::Context) -> C,
        C: Send + Sync + core::fmt::Display + core::fmt::Debug,
    {
        match self {
            Ok(v) => Ok(v),
            Err(e) => Err(e.into_report().context_transform(f)),
        }
    }

    #[inline]
    fn attach<A>(self, attachment: A) -> Result<V, Report<E::Context, Mutable, SendSync>>
    where
        E: IntoReport<SendSync, Ownership = Mutable>,
        A: 'static + Send + Sync + core::fmt::Display + core::fmt::Debug,
    {
        match self {
            Ok(v) => Ok(v),
            Err(e) => Err(e.into_report().attach(attachment)),
        }
    }

    #[inline]
    fn attach_with<A, F>(self, attachment: F) -> Result<V, Report<E::Context, Mutable, SendSync>>
    where
        E: IntoReport<SendSync, Ownership = Mutable>,
        F: FnOnce() -> A,
        A: 'static + Send + Sync + core::fmt::Display + core::fmt::Debug,
    {
        match self {
            Ok(v) => Ok(v),
            Err(e) => Err(e.into_report().attach(attachment())),
        }
    }

    #[inline]
    fn attach_custom<H, A>(self, attachment: A) -> Result<V, Report<E::Context, Mutable, SendSync>>
    where
        E: IntoReport<SendSync, Ownership = Mutable>,
        A: 'static + Send + Sync,
        H: handlers::AttachmentHandler<A>,
    {
        match self {
            Ok(v) => Ok(v),
            Err(e) => Err(e.into_report().attach_custom::<H, _>(attachment)),
        }
    }

    #[inline]
    fn attach_custom_with<H, A, F>(
        self,
        attachment: F,
    ) -> Result<V, Report<E::Context, Mutable, SendSync>>
    where
        E: IntoReport<SendSync, Ownership = Mutable>,
        F: FnOnce() -> A,
        A: 'static + Send + Sync,
        H: handlers::AttachmentHandler<A>,
    {
        match self {
            Ok(v) => Ok(v),
            Err(e) => Err(e.into_report().attach_custom::<H, _>(attachment())),
        }
    }

    #[inline]
    fn local_into_report(self) -> Result<V, Report<E::Context, E::Ownership, Local>>
    where
        E: IntoReport<Local>,
    {
        match self {
            Ok(v) => Ok(v),
            Err(e) => Err(e.into_report()),
        }
    }

    #[inline]
    fn local_context<C>(self, context: C) -> Result<V, Report<C, Mutable, Local>>
    where
        E: IntoReportCollection<Local>,
        C: core::fmt::Display + core::fmt::Debug,
    {
        match self {
            Ok(v) => Ok(v),
            Err(e) => Err(e.into_report_collection().context(context)),
        }
    }

    #[inline]
    fn local_context_with<C, F>(self, context: F) -> Result<V, Report<C, Mutable, Local>>
    where
        E: IntoReportCollection<Local>,
        F: FnOnce() -> C,
        C: core::fmt::Display + core::fmt::Debug,
    {
        match self {
            Ok(v) => Ok(v),
            Err(e) => Err(e.into_report_collection().context(context())),
        }
    }

    #[inline]
    fn local_context_custom<H, C>(self, context: C) -> Result<V, Report<C, Mutable, Local>>
    where
        E: IntoReportCollection<Local>,
        H: handlers::ContextHandler<C>,
    {
        match self {
            Ok(v) => Ok(v),
            Err(e) => Err(e.into_report_collection().context_custom::<H, _>(context)),
        }
    }

    #[inline]
    fn local_context_custom_with<H, C, F>(self, context: F) -> Result<V, Report<C, Mutable, Local>>
    where
        E: IntoReportCollection<Local>,
        F: FnOnce() -> C,
        H: handlers::ContextHandler<C>,
    {
        match self {
            Ok(v) => Ok(v),
            Err(e) => Err(e.into_report_collection().context_custom::<H, _>(context())),
        }
    }

    #[inline]
    fn local_context_to<C>(self) -> Result<V, Report<C, Mutable, Local>>
    where
        E: IntoReport<Local>,
        C: ReportConversion<E::Context, E::Ownership, Local>,
    {
        match self {
            Ok(v) => Ok(v),
            Err(e) => Err(e.into_report().context_to()),
        }
    }

    #[inline]
    fn local_context_transform<C, F>(self, f: F) -> Result<V, Report<C, Mutable, Local>>
    where
        E: IntoReport<Local, Ownership = Mutable>,
        E::Context: Sized,
        F: FnOnce(E::Context) -> C,
        C: core::fmt::Display + core::fmt::Debug,
    {
        match self {
            Ok(v) => Ok(v),
            Err(e) => Err(e.into_report().context_transform(f)),
        }
    }

    #[inline]
    fn local_attach<A>(self, attachment: A) -> Result<V, Report<<E>::Context, Mutable, Local>>
    where
        E: IntoReport<Local, Ownership = Mutable>,
        A: 'static + core::fmt::Display + core::fmt::Debug,
    {
        match self {
            Ok(v) => Ok(v),
            Err(e) => Err(e.into_report().attach(attachment)),
        }
    }

    #[inline]
    fn local_attach_with<A, F>(
        self,
        attachment: F,
    ) -> Result<V, Report<<E>::Context, Mutable, Local>>
    where
        E: IntoReport<Local, Ownership = Mutable>,
        F: FnOnce() -> A,
        A: 'static + core::fmt::Display + core::fmt::Debug,
    {
        match self {
            Ok(v) => Ok(v),
            Err(e) => Err(e.into_report().attach(attachment())),
        }
    }

    #[inline]
    fn local_attach_custom<H, A>(
        self,
        attachment: A,
    ) -> Result<V, Report<<E>::Context, Mutable, Local>>
    where
        A: 'static,
        E: IntoReport<Local, Ownership = Mutable>,
        H: handlers::AttachmentHandler<A>,
    {
        match self {
            Ok(v) => Ok(v),
            Err(e) => Err(e.into_report().attach_custom::<H, _>(attachment)),
        }
    }

    #[inline]
    fn local_attach_custom_with<H, A, F>(
        self,
        attachment: F,
    ) -> Result<V, Report<<E>::Context, Mutable, Local>>
    where
        A: 'static,
        E: IntoReport<Local, Ownership = Mutable>,
        F: FnOnce() -> A,
        H: handlers::AttachmentHandler<A>,
    {
        match self {
            Ok(v) => Ok(v),
            Err(e) => Err(e.into_report().attach_custom::<H, _>(attachment())),
        }
    }
}
