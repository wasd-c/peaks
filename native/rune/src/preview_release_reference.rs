//! Explicit historical fixture: original notes renderer shared with product.
pub(crate) use peaks_rune::native_release_notes::VERSION;
use rune::{El, Tx};

pub(crate) fn overlay<S: 'static>(
    language: usize,
    ack_error: Option<&str>,
    acknowledge: fn(&mut S, &mut Tx),
) -> El {
    use peaks_rune::native_release_notes::{self, PREVIEW_KEYS};
    native_release_notes::overlay(language, ack_error, PREVIEW_KEYS, false, acknowledge)
}
