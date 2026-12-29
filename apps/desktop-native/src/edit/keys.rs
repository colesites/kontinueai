/// A way for cursors to go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act { Left, Right, WordLeft, WordRight, Home, End, Top, Bottom, Rows(isize), Partner }
