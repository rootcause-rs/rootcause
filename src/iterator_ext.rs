use alloc::vec::Vec;
use core::{iter::FusedIterator, mem};

use crate::{IntoReport, report_collection::ReportCollection};

/// Extension methods for collecting all errors of an iterator, and not only the
/// first one.
///
/// [`Iterator::collect`] can also turn an iterator of `Result`s into a single
/// `Result`, but it stops at the first error. The methods here always go
/// through the whole iterator, and return a [`ReportCollection`] if there are
/// any errors. Use them when it is useful to see everything that is wrong at
/// once, for example when validating input.
///
/// Errors that are not already reports are converted, which records the
/// location of the caller. As soon as there is an error, the successful values
/// are dropped.
///
/// # Examples
///
/// ```
/// use rootcause::prelude::*;
///
/// fn parse_ports(line: &str) -> Result<Vec<u16>, Report> {
///     let ports: Vec<u16> = line
///         .split(' ')
///         .map(|word| {
///             word.parse::<u16>()
///                 .attach_with(|| format!("input: {word:?}"))
///         })
///         .collect_reports()
///         .context("Invalid ports")?;
///     Ok(ports)
/// }
///
/// let report: Report = parse_ports("80 http 443 -1").unwrap_err();
/// println!("{report}");
/// # let output = report.to_string();
/// # assert_eq!(report.children().len(), 2);
/// # assert!(output.contains("input: \"http\""));
/// # assert!(output.contains("input: \"-1\""));
/// ```
///
/// This prints both errors:
///
/// ```text
///  ● Invalid ports
///  ├ src/main.rs:11
///  │
///  ├─ ● invalid digit found in string
///  │  ├ src/main.rs:8
///  │  ╰ input: "http"
///  │
///  ╰─ ● invalid digit found in string
///     ├ src/main.rs:8
///     ╰ input: "-1"
/// ```
pub trait IteratorExt<A, E>: Sized + Iterator<Item = Result<A, E>> {
    /// Collects the values into any container, or all errors into a
    /// [`ReportCollection`].
    ///
    /// # Examples
    ///
    /// ```
    /// use std::{collections::BTreeSet, num::ParseIntError};
    ///
    /// use rootcause::{prelude::*, report_collection::ReportCollection};
    ///
    /// fn parse_ports(line: &str) -> Result<BTreeSet<u16>, ReportCollection<ParseIntError>> {
    ///     line.split(' ').map(|word| word.parse()).collect_reports()
    /// }
    ///
    /// assert_eq!(parse_ports("443 80 443").unwrap(), BTreeSet::from([80, 443]));
    /// assert_eq!(parse_ports("80 http -1").unwrap_err().len(), 2);
    /// ```
    #[track_caller]
    fn collect_reports<Container, ThreadSafety>(
        self,
    ) -> Result<Container, ReportCollection<E::Context, ThreadSafety>>
    where
        Container: FromIterator<A>,
        E: IntoReport<ThreadSafety>;

    /// Like [`collect_reports`](IteratorExt::collect_reports), but always
    /// collects into a [`Vec`].
    ///
    /// This means that you do not have to write the type of the container.
    ///
    /// # Examples
    ///
    /// ```
    /// use rootcause::prelude::*;
    ///
    /// # fn main() -> Result<(), Report> {
    /// // The compiler knows that this is a `Vec<u16>`
    /// let ports = "80 443"
    ///     .split(' ')
    ///     .map(|word| word.parse::<u16>())
    ///     .collect_reports_vec()
    ///     .context("Invalid ports")?;
    /// assert_eq!(ports, [80, 443]);
    /// # Ok(())
    /// # }
    /// ```
    #[track_caller]
    fn collect_reports_vec<ThreadSafety>(
        self,
    ) -> Result<Vec<A>, ReportCollection<E::Context, ThreadSafety>>
    where
        E: IntoReport<ThreadSafety>;
}

/// Yields the successful values, and stops at the first error.
struct UntilError<'a, Iter, Error> {
    iter: &'a mut Iter,
    first_error: &'a mut Option<Error>,
}

impl<'a, Iter, Object, Error> Iterator for UntilError<'a, Iter, Error>
where
    Iter: Iterator<Item = Result<Object, Error>>,
{
    type Item = Object;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        if self.first_error.is_some() {
            return None;
        }

        match self.iter.next()? {
            Ok(object) => Some(object),
            Err(err) => {
                *self.first_error = Some(err);
                None
            }
        }
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        if self.first_error.is_some() {
            (0, Some(0))
        } else {
            let (_, upper) = self.iter.size_hint();
            (0, upper)
        }
    }
}

impl<'a, Iter, Object, Error> FusedIterator for UntilError<'a, Iter, Error> where
    Iter: FusedIterator<Item = Result<Object, Error>>
{
}

/// Converts the first error and all errors in the rest of the iterator.
///
/// This uses a loop, because `#[track_caller]` does not apply to closures.
#[track_caller]
fn collect_errors<A, E, ThreadSafety>(
    first_error: E,
    rest: impl Iterator<Item = Result<A, E>>,
) -> ReportCollection<E::Context, ThreadSafety>
where
    E: IntoReport<ThreadSafety>,
{
    let mut collection = ReportCollection::new();
    collection.push(first_error.into_report().into_cloneable());
    for value in rest {
        if let Err(err) = value {
            collection.push(err.into_report().into_cloneable());
        }
    }
    collection
}

impl<A, E, I> IteratorExt<A, E> for I
where
    I: Iterator<Item = Result<A, E>>,
{
    #[inline]
    fn collect_reports<Container, ThreadSafety>(
        mut self,
    ) -> Result<Container, ReportCollection<E::Context, ThreadSafety>>
    where
        Container: FromIterator<A>,
        E: IntoReport<ThreadSafety>,
    {
        let mut first_error = None;
        let result = Container::from_iter(UntilError {
            iter: &mut self,
            first_error: &mut first_error,
        });
        match first_error {
            None => Ok(result),
            Some(err) => {
                mem::drop(result);
                Err(collect_errors(err, self))
            }
        }
    }

    #[inline]
    fn collect_reports_vec<ThreadSafety>(
        mut self,
    ) -> Result<Vec<A>, ReportCollection<E::Context, ThreadSafety>>
    where
        E: IntoReport<ThreadSafety>,
    {
        let mut out = Vec::new();
        while let Some(v) = self.next() {
            match v {
                Ok(v) => out.push(v),
                Err(err) => {
                    mem::drop(out);
                    return Err(collect_errors(err, self));
                }
            }
        }
        Ok(out)
    }
}
