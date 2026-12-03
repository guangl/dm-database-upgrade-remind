use super::Entry;
use std::cmp::Ordering;

pub(crate) struct Change<'a> {
    pub name: &'a str,
    pub before: &'a str,
    pub after: &'a str,
}

#[derive(Default)]
pub(super) struct CatalogDiff<'a> {
    pub changed: Vec<Change<'a>>,
    pub added: Vec<Entry<'a>>,
    pub removed: Vec<Entry<'a>>,
    pub missing_one: Vec<(&'a str, Option<&'a str>, Option<&'a str>)>,
    pub missing_both: Vec<&'a str>,
}

impl<'a> CatalogDiff<'a> {
    /// Both snapshots are sorted by parameter name. Classify them in a single merge.
    pub fn between(mut low: &[Entry<'a>], mut high: &[Entry<'a>]) -> Self {
        let mut diff = Self::default();
        while let (Some((&old, low_tail)), Some((&new, high_tail))) =
            (low.split_first(), high.split_first())
        {
            match old.0.cmp(new.0) {
                Ordering::Less => {
                    diff.removed.push(old);
                    low = low_tail;
                }
                Ordering::Greater => {
                    diff.added.push(new);
                    high = high_tail;
                }
                Ordering::Equal => {
                    let name = old.0;
                    match (old.1, new.1) {
                        (Some(before), Some(after)) if before != after => {
                            diff.changed.push(Change {
                                name,
                                before,
                                after,
                            });
                        }
                        (Some(_), Some(_)) => {}
                        (None, None) => diff.missing_both.push(name),
                        (before, after) => diff.missing_one.push((name, before, after)),
                    }
                    low = low_tail;
                    high = high_tail;
                }
            }
        }
        diff.removed.extend_from_slice(low);
        diff.added.extend_from_slice(high);
        diff
    }
}
