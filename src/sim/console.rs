//! The console of the virtual device: the standard output, and a copy for
//! the serial port as on the scope.

use std::fmt;
use std::io::Write;

#[doc(hidden)]
pub fn print(args: fmt::Arguments) {
    let text = args.to_string();
    crate::port::log(text.replace('\n', "\r\n").as_bytes());
    if !crate::sim::options().quiet {
        // Nobody reads it any more, as with `| head`: not a reason to
        // stop.
        let _ = std::io::stdout().write_all(text.as_bytes());
    }
}
