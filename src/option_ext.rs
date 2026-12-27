//! Turn a `None` into a [`Report`] with the [`OptionExt`] trait.
//!
//! The trait is not part of the [`prelude`](crate::prelude), so you need to
//! import it yourself. Note that `value.context("...")?` then looks the same
//! for an `Option` and a `Result`. If you prefer to see the difference, call
//! [`ok_or_report`](OptionExt::ok_or_report) first, or use
//! [`Option::ok_or_else`] with [`report!`](crate::report!).

use crate::{
    Report, ReportConversion, handlers,
    markers::{Local, Mutable, SendSync},
};

/// The error used by [`OptionExt`] when a value is missing.
///
/// It contains the name of the type that was expected.
///
/// # Examples
///
/// ```
/// use rootcause::option_ext::NoneError;
///
/// let error: NoneError = NoneError::new::<u16>();
/// assert_eq!(error.to_string(), "Expected value of type u16, but found None");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct NoneError {
    /// The type name of the expected value.
    type_name: &'static str,
}

impl NoneError {
    /// Creates an error for a missing value of type `T`.
    ///
    /// This is useful for returning the same error as [`OptionExt`] from code
    /// that does not have an `Option`.
    ///
    /// # Examples
    ///
    /// ```
    /// use rootcause::{option_ext::NoneError, prelude::*};
    ///
    /// fn first_word(line: &str) -> Result<&str, Report<NoneError>> {
    ///     if line.is_empty() {
    ///         return Err(report!(NoneError::new::<&str>()));
    ///     }
    ///     Ok(line.split(' ').next().unwrap_or(line))
    /// }
    ///
    /// assert_eq!(first_word("hello world").unwrap(), "hello");
    /// assert!(first_word("").is_err());
    /// ```
    #[must_use]
    pub fn new<T: ?Sized>() -> Self {
        Self {
            type_name: core::any::type_name::<T>(),
        }
    }

    #[must_use]
    #[track_caller]
    fn new_sendsync_report<T: ?Sized>() -> Report<NoneError, Mutable, SendSync> {
        Report::new(Self::new::<T>())
    }

    #[must_use]
    #[track_caller]
    fn new_local_report<T: ?Sized>() -> Report<NoneError, Mutable, Local> {
        Report::new_local(Self::new::<T>())
    }
}

impl core::fmt::Display for NoneError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(
            f,
            "Expected value of type {}, but found None",
            self.type_name
        )
    }
}

impl core::error::Error for NoneError {}

/// Extension methods for turning a `None` into a [`Report`].
///
/// All methods return the value of a `Some` unchanged. For a `None`, they
/// create a report with a [`NoneError`], and record the location of the caller.
///
/// The methods work like the ones with the same names on
/// [`ResultExt`](crate::prelude::ResultExt), where you can also read about the
/// `_with`, `_custom` and `local_` variants. The other methods of `ResultExt`,
/// such as [`attach`](crate::prelude::ResultExt::attach), can be used on the
/// `Result` that you get back.
///
/// # Examples
///
/// ```
/// use std::collections::HashMap;
///
/// use rootcause::{option_ext::OptionExt, prelude::*};
///
/// fn port<'a>(settings: &HashMap<&str, &'a str>) -> Result<&'a str, Report> {
///     let port: &str = settings
///         .get("port")
///         .copied()
///         .context("Missing setting")
///         .attach("name: port")?;
///     Ok(port)
/// }
///
/// let report: Report = port(&HashMap::new()).unwrap_err();
/// println!("{report}");
/// # let output = report.to_string();
/// # let lines: Vec<&str> = output.lines().filter(|line| !line.contains(".rs:")).collect();
/// # assert_eq!(lines, [
/// #     "",
/// #     " ● Missing setting",
/// #     " ├ name: port",
/// #     " │",
/// #     " ● Expected value of type &str, but found None",
/// # ]);
/// ```
///
/// This prints:
///
/// ```text
///  ● Missing setting
///  ├ src/main.rs:9
///  ├ name: port
///  │
///  ● Expected value of type &str, but found None
///  ╰ src/main.rs:9
/// ```
pub trait OptionExt<V> {
    /// Turns a `None` into a report with only a [`NoneError`].
    ///
    /// # Examples
    ///
    /// ```
    /// use rootcause::{
    ///     option_ext::{NoneError, OptionExt},
    ///     prelude::*,
    /// };
    ///
    /// let ports: Vec<u16> = vec![];
    /// let result: Result<u16, Report<NoneError>> = ports.first().copied().ok_or_report();
    ///
    /// let report: Report<NoneError> = result.unwrap_err();
    /// assert_eq!(report.current_context(), &NoneError::new::<u16>());
    /// ```
    #[track_caller]
    fn ok_or_report(self) -> Result<V, Report<NoneError, Mutable, SendSync>>;

    /// Turns a `None` into a report that describes what you were trying to do.
    ///
    /// The [`NoneError`] becomes a child of the new report.
    ///
    /// # Examples
    ///
    /// ```
    /// use rootcause::{option_ext::OptionExt, prelude::*};
    ///
    /// fn extension(file_name: &str) -> Result<&str, Report<&'static str>> {
    ///     let (_, extension) = file_name
    ///         .rsplit_once('.')
    ///         .context("The file has no extension")?;
    ///     Ok(extension)
    /// }
    ///
    /// assert_eq!(extension("ports.txt").unwrap(), "txt");
    ///
    /// let report: Report<&'static str> = extension("ports").unwrap_err();
    /// assert_eq!(report.current_context(), &"The file has no extension");
    /// assert_eq!(report.children().len(), 1);
    /// ```
    #[track_caller]
    fn context<C>(self, context: C) -> Result<V, Report<C, Mutable, SendSync>>
    where
        C: Send + Sync + core::fmt::Display + core::fmt::Debug;

    /// Like [`context`](OptionExt::context), but only creates the context if
    /// the value is missing.
    ///
    /// # Examples
    ///
    /// ```
    /// # use std::collections::HashMap;
    /// #
    /// use rootcause::{option_ext::OptionExt, prelude::*};
    ///
    /// # fn check(settings: &HashMap<&str, &str>) -> Result<(), Report> {
    /// for name in ["host", "port"] {
    ///     // The message is only formatted for the settings that are missing
    ///     let value: &&str = settings
    ///         .get(name)
    ///         .context_with(|| format!("Missing setting: {name}"))?;
    ///     println!("{name} = {value}");
    /// }
    /// # Ok(())
    /// # }
    /// # let report: Report = check(&HashMap::from([("host", "localhost")])).unwrap_err();
    /// # assert_eq!(report.format_current_context().to_string(), "Missing setting: port");
    /// ```
    #[track_caller]
    fn context_with<C, F>(self, context: F) -> Result<V, Report<C, Mutable, SendSync>>
    where
        F: FnOnce() -> C,
        C: Send + Sync + core::fmt::Display + core::fmt::Debug;

    /// Like [`context`](OptionExt::context), but uses the handler `H` to format
    /// the context.
    ///
    /// # Examples
    ///
    /// Using a context that does not implement `Display`:
    ///
    /// ```
    /// # use std::collections::HashMap;
    /// #
    /// use rootcause::{option_ext::OptionExt, prelude::*};
    ///
    /// #[derive(Debug, PartialEq)]
    /// enum Setting {
    ///     Host,
    ///     Port,
    /// }
    ///
    /// let settings: HashMap<&str, u16> = HashMap::new();
    /// let result: Result<&u16, Report<Setting>> = settings
    ///     .get("port")
    ///     .context_custom::<handlers::Debug, _>(Setting::Port);
    ///
    /// // The caller can check which setting is missing
    /// assert_eq!(result.unwrap_err().current_context(), &Setting::Port);
    /// ```
    #[track_caller]
    fn context_custom<H, C>(self, context: C) -> Result<V, Report<C, Mutable, SendSync>>
    where
        C: Send + Sync,
        H: handlers::ContextHandler<C>;

    /// Like [`context_custom`](OptionExt::context_custom), but only creates the
    /// context if the value is missing.
    ///
    /// # Examples
    ///
    /// ```
    /// # use std::collections::HashMap;
    /// #
    /// use rootcause::{option_ext::OptionExt, prelude::*};
    ///
    /// #[derive(Debug)]
    /// struct MissingSetting {
    ///     name: String,
    ///     available: Vec<String>,
    /// }
    ///
    /// let settings: HashMap<&str, &str> = HashMap::from([("prot", "80")]);
    /// let result: Result<&&str, Report<MissingSetting>> = settings
    ///     .get("port")
    ///     // The names are only collected if the setting is missing
    ///     .context_custom_with::<handlers::Debug, _, _>(|| MissingSetting {
    ///         name: "port".to_string(),
    ///         available: settings.keys().map(|name| name.to_string()).collect(),
    ///     });
    /// assert_eq!(result.unwrap_err().current_context().available, ["prot"]);
    /// ```
    #[track_caller]
    fn context_custom_with<H, C, F>(self, context: F) -> Result<V, Report<C, Mutable, SendSync>>
    where
        F: FnOnce() -> C,
        C: Send + Sync,
        H: handlers::ContextHandler<C>;

    /// Turns a `None` into a report with the context `C`, using its
    /// [`ReportConversion`] impl.
    ///
    /// This lets you decide in one place how your own error type represents a
    /// missing value.
    ///
    /// # Examples
    ///
    /// ```
    /// use rootcause::{
    ///     ReportConversion,
    ///     option_ext::{NoneError, OptionExt},
    ///     prelude::*,
    /// };
    ///
    /// #[derive(Debug, PartialEq)]
    /// enum AppError {
    ///     MissingValue,
    /// }
    /// # impl std::fmt::Display for AppError {
    /// #     fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    /// #         write!(f, "missing value")
    /// #     }
    /// # }
    ///
    /// impl<O, T> ReportConversion<NoneError, O, T> for AppError
    /// where
    ///     AppError: markers::ObjectMarkerFor<T>,
    /// {
    ///     fn convert_report(report: Report<NoneError, O, T>) -> Report<Self, markers::Mutable, T> {
    ///         report.context(AppError::MissingValue)
    ///     }
    /// }
    ///
    /// fn parse_endpoint(line: &str) -> Result<(&str, &str), Report<AppError>> {
    ///     let mut words = line.split_whitespace();
    ///     Ok((words.next().context_to()?, words.next().context_to()?))
    /// }
    ///
    /// let report: Report<AppError> = parse_endpoint("localhost").unwrap_err();
    /// assert_eq!(report.current_context(), &AppError::MissingValue);
    /// ```
    #[track_caller]
    fn context_to<C>(self) -> Result<V, Report<C, Mutable, SendSync>>
    where
        C: ReportConversion<NoneError, Mutable, SendSync>;

    /// Like [`context`](OptionExt::context), but also works for contexts that
    /// are not `Send + Sync`.
    ///
    /// # Examples
    ///
    /// ```
    /// # use std::rc::Rc;
    /// #
    /// use rootcause::{option_ext::OptionExt, prelude::*};
    ///
    /// // Shared with the rest of the program, and not `Send + Sync`
    /// let file_name: Rc<str> = Rc::from("ports.txt");
    /// let ports: Vec<u16> = vec![];
    ///
    /// let result: Result<&u16, Report<Rc<str>, markers::Mutable, markers::Local>> =
    ///     ports.first().local_context(file_name);
    /// assert_eq!(&**result.unwrap_err().current_context(), "ports.txt");
    /// ```
    #[track_caller]
    fn local_context<C>(self, context: C) -> Result<V, Report<C, Mutable, Local>>
    where
        C: core::fmt::Display + core::fmt::Debug;

    /// Like [`context_with`](OptionExt::context_with), but also works for
    /// contexts that are not `Send + Sync`.
    ///
    /// # Examples
    ///
    /// ```
    /// # use std::rc::Rc;
    /// #
    /// use rootcause::{option_ext::OptionExt, prelude::*};
    ///
    /// // Shared with the rest of the program, and not `Send + Sync`
    /// let file_name: Rc<str> = Rc::from("ports.txt");
    /// let ports: Vec<u16> = vec![];
    ///
    /// let result: Result<&u16, Report<Rc<str>, markers::Mutable, markers::Local>> = ports
    ///     .first()
    ///     .local_context_with(|| Rc::clone(&file_name));
    /// assert!(Rc::ptr_eq(result.unwrap_err().current_context(), &file_name));
    /// ```
    #[track_caller]
    fn local_context_with<C, F>(self, context: F) -> Result<V, Report<C, Mutable, Local>>
    where
        F: FnOnce() -> C,
        C: core::fmt::Display + core::fmt::Debug;

    /// Like [`context_custom`](OptionExt::context_custom), but also works for
    /// contexts that are not `Send + Sync`.
    ///
    /// # Examples
    ///
    /// ```
    /// # use std::rc::Rc;
    /// #
    /// use rootcause::{option_ext::OptionExt, prelude::*};
    ///
    /// #[derive(Debug)]
    /// struct EmptyFile {
    ///     // Shared with the rest of the program, and not `Send + Sync`
    ///     name: Rc<str>,
    /// }
    ///
    /// let file_name: Rc<str> = Rc::from("ports.txt");
    /// let ports: Vec<u16> = vec![];
    /// let result: Result<&u16, Report<EmptyFile, markers::Mutable, markers::Local>> = ports
    ///     .first()
    ///     .local_context_custom::<handlers::Debug, _>(EmptyFile { name: file_name });
    /// assert_eq!(&*result.unwrap_err().current_context().name, "ports.txt");
    /// ```
    #[track_caller]
    fn local_context_custom<H, C>(self, context: C) -> Result<V, Report<C, Mutable, Local>>
    where
        C: 'static,
        H: handlers::ContextHandler<C>;

    /// Like [`context_custom_with`](OptionExt::context_custom_with), but also
    /// works for contexts that are not `Send + Sync`.
    ///
    /// # Examples
    ///
    /// ```
    /// # use std::rc::Rc;
    /// #
    /// use rootcause::{option_ext::OptionExt, prelude::*};
    ///
    /// #[derive(Debug)]
    /// struct EmptyFile {
    ///     // Shared with the rest of the program, and not `Send + Sync`
    ///     name: Rc<str>,
    /// }
    ///
    /// let file_name: Rc<str> = Rc::from("ports.txt");
    /// let ports: Vec<u16> = vec![];
    /// let result: Result<&u16, Report<EmptyFile, markers::Mutable, markers::Local>> = ports
    ///     .first()
    ///     .local_context_custom_with::<handlers::Debug, _, _>(|| EmptyFile {
    ///         name: Rc::clone(&file_name),
    ///     });
    /// assert_eq!(&*result.unwrap_err().current_context().name, "ports.txt");
    /// ```
    #[track_caller]
    fn local_context_custom_with<H, C, F>(self, context: F) -> Result<V, Report<C, Mutable, Local>>
    where
        F: FnOnce() -> C,
        C: 'static,
        H: handlers::ContextHandler<C>;

    /// Like [`context_to`](OptionExt::context_to), but also works for contexts
    /// that are not `Send + Sync`.
    ///
    /// # Examples
    ///
    /// ```
    /// # use std::rc::Rc;
    /// #
    /// use rootcause::{
    ///     ReportConversion,
    ///     option_ext::{NoneError, OptionExt},
    ///     prelude::*,
    /// };
    ///
    /// #[derive(Debug)]
    /// struct MissingValue {
    ///     // `Rc` is not `Send + Sync`
    ///     message: Rc<str>,
    /// }
    /// # impl std::fmt::Display for MissingValue {
    /// #     fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    /// #         write!(f, "{}", self.message)
    /// #     }
    /// # }
    ///
    /// // Only implemented for `Local` reports
    /// impl<O> ReportConversion<NoneError, O, markers::Local> for MissingValue {
    ///     fn convert_report(
    ///         report: Report<NoneError, O, markers::Local>,
    ///     ) -> Report<Self, markers::Mutable, markers::Local> {
    ///         let message: Rc<str> = Rc::from(report.current_context().to_string());
    ///         report.context(MissingValue { message })
    ///     }
    /// }
    ///
    /// let ports: Vec<u16> = vec![];
    /// let result: Result<u16, Report<MissingValue, markers::Mutable, markers::Local>> =
    ///     ports.first().copied().local_context_to();
    /// assert_eq!(
    ///     &*result.unwrap_err().current_context().message,
    ///     "Expected value of type u16, but found None"
    /// );
    /// ```
    #[track_caller]
    fn local_context_to<C>(self) -> Result<V, Report<C, Mutable, Local>>
    where
        C: ReportConversion<NoneError, Mutable, Local>;
}

impl<V> OptionExt<V> for Option<V> {
    #[inline]
    fn ok_or_report(self) -> Result<V, Report<NoneError, Mutable, SendSync>> {
        match self {
            Some(v) => Ok(v),
            None => Err(NoneError::new_sendsync_report::<V>()),
        }
    }

    #[inline]
    fn context<C>(self, context: C) -> Result<V, Report<C, Mutable, SendSync>>
    where
        C: Send + Sync + core::fmt::Display + core::fmt::Debug,
    {
        match self {
            Some(v) => Ok(v),
            None => Err(NoneError::new_sendsync_report::<V>().context(context)),
        }
    }

    #[inline]
    fn context_with<C, F>(self, context: F) -> Result<V, Report<C, Mutable, SendSync>>
    where
        F: FnOnce() -> C,
        C: Send + Sync + core::fmt::Display + core::fmt::Debug,
    {
        match self {
            Some(v) => Ok(v),
            None => Err(NoneError::new_sendsync_report::<V>().context(context())),
        }
    }

    #[inline]
    fn context_custom<H, C>(self, context: C) -> Result<V, Report<C, Mutable, SendSync>>
    where
        C: Send + Sync,
        H: handlers::ContextHandler<C>,
    {
        match self {
            Some(v) => Ok(v),
            None => Err(NoneError::new_sendsync_report::<V>().context_custom::<H, _>(context)),
        }
    }

    #[inline]
    fn context_custom_with<H, C, F>(self, context: F) -> Result<V, Report<C, Mutable, SendSync>>
    where
        F: FnOnce() -> C,
        C: Send + Sync,
        H: handlers::ContextHandler<C>,
    {
        match self {
            Some(v) => Ok(v),
            None => Err(NoneError::new_sendsync_report::<V>().context_custom::<H, _>(context())),
        }
    }

    #[inline]
    fn context_to<C>(self) -> Result<V, Report<C, Mutable, SendSync>>
    where
        C: ReportConversion<NoneError, Mutable, SendSync>,
    {
        match self {
            Some(v) => Ok(v),
            None => Err(NoneError::new_sendsync_report::<V>().context_to()),
        }
    }

    #[inline]
    fn local_context<C>(self, context: C) -> Result<V, Report<C, Mutable, Local>>
    where
        C: core::fmt::Display + core::fmt::Debug,
    {
        match self {
            Some(v) => Ok(v),
            None => Err(NoneError::new_local_report::<V>().context(context)),
        }
    }

    #[inline]
    fn local_context_with<C, F>(self, context: F) -> Result<V, Report<C, Mutable, Local>>
    where
        F: FnOnce() -> C,
        C: core::fmt::Display + core::fmt::Debug,
    {
        match self {
            Some(v) => Ok(v),
            None => Err(NoneError::new_local_report::<V>().context(context())),
        }
    }

    #[inline]
    fn local_context_custom<H, C>(self, context: C) -> Result<V, Report<C, Mutable, Local>>
    where
        C: 'static,
        H: handlers::ContextHandler<C>,
    {
        match self {
            Some(v) => Ok(v),
            None => Err(NoneError::new_local_report::<V>().context_custom::<H, _>(context)),
        }
    }

    #[inline]
    fn local_context_custom_with<H, C, F>(self, context: F) -> Result<V, Report<C, Mutable, Local>>
    where
        F: FnOnce() -> C,
        C: 'static,
        H: handlers::ContextHandler<C>,
    {
        match self {
            Some(v) => Ok(v),
            None => Err(NoneError::new_local_report::<V>().context_custom::<H, _>(context())),
        }
    }

    #[inline]
    fn local_context_to<C>(self) -> Result<V, Report<C, Mutable, Local>>
    where
        C: ReportConversion<NoneError, Mutable, Local>,
    {
        match self {
            Some(v) => Ok(v),
            None => Err(NoneError::new_local_report::<V>().context_to()),
        }
    }
}
