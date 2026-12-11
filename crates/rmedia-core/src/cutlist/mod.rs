//! Cut lists (feature 006): new sources of clips. Embedded chapters, YouTube chapter text,
//! CMX3600 EDLs and LosslessCut CSV files are read, checked completely, and turned into the
//! same clips a clip list gives (specs/006-cut-lists/data-model.md).

pub mod chapters;
pub mod edl;
pub mod losslesscut;
pub mod timebase;
pub mod youtube;
