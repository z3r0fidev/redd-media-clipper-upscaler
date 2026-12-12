//! Cut lists and chapters (feature 006, contracts/tauri-commands.md): each command is a thin
//! call into `rmedia_core::cutlist`. Imports are expanded at once into explicit clips with a
//! `from` origin, planned by the same core planner as the CLI (research R10, SC-006).

use rmedia_core::cutlist::chapters::ChapterSelect;
use rmedia_core::cutlist::expand::{self, ChapterRow, ResolvedField};
use rmedia_core::cutlist::{self, CutListKind, CutListReport, edl};
use rmedia_core::request::{ClipFrom, CutSource, Origin, SourceRequest, StartTimecode};
use rmedia_core::time::{EndRef, TimeRef};

use super::*;

/// The most EDL source names offered to choose from.
const MAX_EDL_SOURCES: usize = 100;

/// An import: the queue manifest of explicit clips, what each source skipped and why, the
/// warnings, or the EDL sources to choose from when the videos don't say which.
#[derive(Debug, Clone, Serialize)]
pub struct CutImport {
    /// `None` when `edl_sources` asks the user to choose first.
    pub manifest: Option<Value>,
    pub cut_lists: Vec<CutListReport>,
    pub warnings: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub edl_sources: Vec<String>,
}

impl AppState {
    /// A time field's text resolved against its source: timecode and frame numbers need the
    /// source; clock times don't (no probe).
    pub async fn resolve_time(
        &self,
        text: &str,
        path: &Path,
        end: bool,
        start_timecode: Option<&str>,
    ) -> OpResult<ResolvedField> {
        let start = start_timecode.map(StartTimecode::parse).transpose()?;
        let clock = if end {
            match EndRef::parse(text).map_err(|e| e.to_string())? {
                EndRef::At(TimeRef::Clock(t)) => Some((t, false)),
                EndRef::Duration(TimeRef::Clock(t)) => Some((t, true)),
                _ => None,
            }
        } else {
            TimeRef::parse(text).map_err(|e| e.to_string())?.as_clock().map(|t| (t, false))
        };
        if let Some((t, length)) = clock {
            return Ok(ResolvedField {
                seconds: t.as_secs_f64(),
                frame: None,
                written: None,
                length,
                to_end: false,
            });
        }
        // The cached probe (allow-listed): a queue of timecode rows probes each source once.
        let media = self.probe(path).await?;
        let (tools, _) = self.engine().await?;
        expand::resolve_field(&tools, &media, text, end, start.as_ref(), &CancellationToken::new()).await
    }

    /// The video's chapters in user time (empty when it has none).
    pub async fn chapters(&self, path: &Path) -> OpResult<Vec<ChapterRow>> {
        let media = self.probe(path).await?;
        Ok(expand::chapter_rows(&media))
    }

    /// A cut-list file picked with **Import cut list…**, applied to `sources`, as explicit clips.
    pub async fn load_cut_list(
        &self,
        list: &Path,
        kind: Option<CutListKind>,
        sources: &[PathBuf],
        edl_source: Option<&str>,
    ) -> OpResult<CutImport> {
        let Some(list) = lock(&self.allowed).list_path(list) else {
            return Err("open the cut list with Import cut list…".into());
        };
        let list = list.as_path();
        let sources = self.allowed_sources(sources)?;
        let edl_source = edl_source.map(str::trim).filter(|s| !s.is_empty());
        let mut cuts = cutlist::load(list, kind, edl_source).map_err(issues_text)?;
        match &mut cuts {
            // A clip list's rows show the list line they came from.
            CutSource::Clips(clips) => {
                for c in clips.iter_mut() {
                    c.from = Some(ClipFrom { origin: c.origin.clone(), transition: None });
                }
            }
            // An EDL that names several sources, none of them these videos: ask which.
            CutSource::List(l) if l.kind == CutListKind::Edl && edl_source.is_none() => {
                let n = sources.len();
                let picked = sources.iter().map(|s| edl::select_events(l, s, n, None)).collect::<Vec<_>>();
                let fails = picked.iter().any(Result::is_err)
                    || (n > 1
                        && picked.iter().all(|p| p.as_ref().is_ok_and(|s| s.unmatched_single.is_some())));
                let names = edl::source_names(l, MAX_EDL_SOURCES);
                if fails && !names.is_empty() {
                    return Ok(CutImport {
                        manifest: None,
                        cut_lists: Vec::new(),
                        warnings: Vec::new(),
                        edl_sources: names,
                    });
                }
            }
            _ => {}
        }
        self.expand_to_queue(sources.into_iter().map(|p| source(p, cuts.clone())).collect()).await
    }

    /// **Cut by chapters…**: one clip per selected chapter of each source (all when neither a
    /// selection nor titles are given).
    pub async fn cut_by_chapters(
        &self,
        sources: &[PathBuf],
        select: Option<&str>,
        titles: &[String],
    ) -> OpResult<CutImport> {
        let sources = self.allowed_sources(sources)?;
        let numbers = match select.map(str::trim).filter(|s| !s.is_empty()) {
            Some(s) => ChapterSelect::parse_numbers(s)?,
            None => Vec::new(),
        };
        let titles = titles.iter().map(|t| t.trim().to_owned()).filter(|t| !t.is_empty()).collect();
        let select = ChapterSelect { numbers, titles };
        self.expand_to_queue(
            sources.into_iter().map(|p| source(p, CutSource::Chapters { select: select.clone() })).collect(),
        )
        .await
    }

    fn allowed_sources(&self, sources: &[PathBuf]) -> OpResult<Vec<PathBuf>> {
        if sources.is_empty() {
            return Err("choose the videos to cut first".into());
        }
        let mut out: Vec<PathBuf> = Vec::new();
        for s in sources {
            let p = self.require_allowed(s)?;
            // The same video twice would plan its clips twice.
            if !out.contains(&p) {
                out.push(p);
            }
        }
        Ok(out)
    }

    /// Plans `sources` with the core planner and returns them as explicit clips.
    pub(super) async fn expand_to_queue(&self, sources: Vec<SourceRequest>) -> OpResult<CutImport> {
        let req = BatchRequest { defaults: Options::default(), sources };
        let (tools, caps) = self.engine().await?;
        let x = expand::expand(&req, &tools, &caps, &CancellationToken::new()).await.map_err(issues_text)?;
        Ok(CutImport {
            manifest: Some(manifest_value(&x.request, &PartialOptions::default())?),
            cut_lists: x.reports,
            warnings: x.warnings.iter().map(ToString::to_string).collect(),
            edl_sources: Vec::new(),
        })
    }

    /// Whether a manifest may read the cut list it names: only one the user picked, or a
    /// `.txt`/`.edl`/`.csv` file inside a folder they picked (contracts/manifest.md › Security).
    /// Refused unread, so a manifest can't make the app quote the lines of other files there
    /// (keys, `.env` files). Judged on the canonical path, so a link named `cuts.txt` counts as
    /// the file it points to, and that checked path is the one returned for reading.
    pub(super) fn may_read_cut_list(&self, p: &Path) -> Result<PathBuf, String> {
        let refused = || {
            format!(
                "{} was not opened in rmedia; open it with Import cut list… (or pick its folder) first",
                p.display()
            )
        };
        if super::allowed::is_network_path(p) {
            return Err(refused());
        }
        let Some((canonical, _)) = Allowed::key(p) else { return Err(refused()) };
        let a = lock(&self.allowed);
        let list_name = matches!(
            canonical.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref(),
            Some("txt" | "edl" | "csv")
        );
        if a.is_list(&canonical) || (list_name && a.is_picked(&canonical)) {
            Ok(canonical)
        } else {
            Err(refused())
        }
    }
}

fn source(path: PathBuf, cuts: CutSource) -> SourceRequest {
    SourceRequest {
        path,
        cuts,
        start_timecode: None,
        overrides: PartialOptions::default(),
        origin: Origin::Gui,
    }
}
