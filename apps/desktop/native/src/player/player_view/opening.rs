//! Directory enumeration and natural sorting can take seconds on network drives.
//! Only commit a complete request to the queue while it still owns the selection.
use super::{Context, PlayerView, Task};
use crate::{
    media_paths::{Rejected, collect_media_files_cancellable, rejection},
    player::controller::media::arrange,
};
use std::{collections::VecDeque, rc::Rc};
use tokio::sync::oneshot::{self, error::TryRecvError};

type Files = Result<Found, String>;

struct Found {
    paths: Vec<String>,
    seen: Option<Vec<String>>,
    rejected: Option<(Rejected, String)>,
}

pub(in crate::player) struct FileRequest(oneshot::Receiver<Files>);

impl FileRequest {
    pub(in crate::player) fn start(paths: Vec<String>) -> Self {
        Self::picked(paths, None)
    }

    /// `seen` is the file list the paths were picked from, in its order.
    pub(super) fn picked(paths: Vec<String>, seen: Option<Vec<String>>) -> Self {
        let (tx, rx) = oneshot::channel();
        if let Err(error) = std::thread::Builder::new()
            .name("open-media".into())
            .spawn(move || {
                let files = collect_media_files_cancellable(&paths, || tx.is_closed());
                let _ = tx.send(files.map(|mut found| {
                    let mut seen = seen;
                    if let [first, _, ..] = found.as_slice() {
                        let first = first.clone();
                        arrange(&mut found, &first, seen.take());
                    }
                    Found {
                        rejected: found.is_empty().then(|| rejection(&paths)).flatten(),
                        paths: found,
                        seen,
                    }
                }));
            })
        {
            eprintln!("Starting file enumeration: {error}");
        }
        Self(rx)
    }
}

pub(super) struct PendingFiles {
    generation: u64,
    owner: Rc<()>,
    append: VecDeque<FileRequest>,
    _wait: Task<()>,
}

impl PlayerView {
    pub(super) fn cancel_stale_files(&mut self, privacy_changed: bool) {
        if let Some(request) = &self.pending_files
            && (request.generation != self.controller.media_generation() || privacy_changed)
        {
            self.pending_files = None;
            #[cfg(windows)]
            if !self.controller.awaiting_playback_core() {
                self.video_preparation = None;
            }
        }
    }

    pub(in crate::player) fn open_files(
        &mut self,
        mut files: FileRequest,
        append: bool,
        cx: &mut Context<Self>,
    ) {
        if append && let Some(request) = &mut self.pending_files {
            request.append.push_back(files);
            return;
        }
        self.pending_files = None;
        let closed = || Err("Media file enumeration interrupted".to_owned());
        match files.0.try_recv() {
            Ok(paths) => self.finish_files(paths, append, cx),
            Err(TryRecvError::Closed) => self.finish_files(closed(), append, cx),
            Err(TryRecvError::Empty) => {
                let generation = self.controller.media_generation();
                // Two pending opens may share a generation until one commits.
                let owner = Rc::new(());
                let marker = Rc::clone(&owner);
                let wait = cx.spawn(async move |view, cx| {
                    let result = files.0.await.unwrap_or_else(|_| closed());
                    let _ = view.update(cx, |view, cx| {
                        let Some(request) = view
                            .pending_files
                            .take_if(|r| Rc::ptr_eq(&r.owner, &marker))
                        else {
                            return;
                        };
                        if generation == view.controller.media_generation() {
                            view.finish_files(result, append, cx);
                            for next in request.append {
                                view.open_files(next, true, cx);
                            }
                        }
                    });
                });
                self.pending_files = Some(PendingFiles {
                    generation,
                    owner,
                    append: VecDeque::new(),
                    _wait: wait,
                });
            }
        }
    }

    fn finish_files(&mut self, files: Files, append: bool, cx: &mut Context<Self>) {
        let opened = files.map_err(anyhow::Error::msg).and_then(|files| {
            if let Some((reason, name)) = files.rejected {
                self.controller.report_rejected(reason, &name);
                return Ok(());
            }
            let single = !append && files.paths.len() == 1;
            self.controller.open_ordered(files.paths, append)?;
            if single {
                self.controller.follow_folder(files.seen);
            }
            Ok(())
        });
        if let Err(error) = opened {
            self.controller.report_error(error);
        }
        #[cfg(windows)]
        if !self.controller.awaiting_playback_core() {
            self.video_preparation = None;
        }
        self.after_command(cx);
    }
}
