//! Native media components with synthetic titles. Artwork IDs are host grants,
//! so this fixture deliberately exercises the host's missing-artwork state.
use super::{C, Gallery, ViewResponse, Widget, action};
use sassy_plugin_sdk::{ActionChoice, NativePage, PageItem, PageLayout, PosterDensity};

pub(super) const TITLES: [&str; 16] = [
    "Night Train",
    "The Last Lighthouse",
    "High Tide",
    "Winter Garden",
    "Above the City",
    "The Glass River",
    "Southbound",
    "After the Rain",
    "The Blue Hour",
    "Mountain Echoes",
    "Postcards from Spring",
    "A Summer at Sea",
    "Night Market",
    "Silent Harbour",
    "Distant Hills",
    "The Last Train Home",
];

fn item(group: &str, i: usize) -> PageItem {
    PageItem {
        id: format!("{group}-{i}"),
        title: TITLES[i].into(),
        detail: format!("{}  ·  {} {}", 2026 - i % 6, 72 + i * 3, "min"),
        image: None,
        page: Some(format!("open-{i}")),
        play: Some(format!("play-{i}")),
        badge: match i % 4 {
            0 => "4K",
            1 => "HDR",
            2 => "New",
            _ => "",
        }
        .into(),
        progress: [36, 72, 0, 100, 14, 0][i % 6],
    }
}

pub(super) fn shelves(out: &mut ViewResponse) {
    out.label("Click for details or double-click to simulate playback.");
    for (id, title, landscape) in [
        ("wide", "Landscape · 16∶9", true),
        ("posters", "Posters · 2∶3", false),
    ] {
        out.components.push(C::Shelf {
            id: id.into(),
            title: title.into(),
            landscape,
            items: (0..TITLES.len()).map(|i| item(id, i)).collect(),
        });
    }
    out.components.push(C::Spotlight {
        item: item("feature", 0),
        summary:
            "On the last night train, a photographer discovers a roll of film from the future."
                .into(),
        action: "Simulate playback".into(),
    });
}

impl Gallery {
    fn segments(&self, out: &mut ViewResponse, id: &str, title: &str, labels: &[&str]) -> usize {
        let index = self
            .fields
            .get(id)
            .and_then(|v| v.parse().ok())
            .filter(|&i| i < labels.len())
            .unwrap_or(0);
        self.control(
            out,
            id,
            title,
            Widget::SegmentedControl {
                index,
                options: labels.iter().map(|&label| label.into()).collect(),
            },
        );
        index
    }

    pub(super) fn layouts(&self, out: &mut ViewResponse) {
        let titles = ["Posters", "Wide", "Grid", "List"];
        let mode = self.segments(out, "mode", "Layout", &titles);
        let layout = match mode {
            3 => PageLayout::List {},
            2 => PageLayout::Grid { columns: 4 },
            _ => {
                let density = match self.segments(
                    out,
                    "density",
                    "Density",
                    &["Standard", "Compact", "Roomy"],
                ) {
                    1 => PosterDensity::Compact,
                    2 => PosterDensity::Comfortable,
                    _ => PosterDensity::Standard,
                };
                if mode == 0 {
                    PageLayout::Posters { density }
                } else {
                    PageLayout::Landscape { density }
                }
            }
        };
        let id = format!("layout-{mode}");
        out.components.push(C::FormScope { id: id.clone() });
        out.components.push(C::Page {
            page: NativePage {
                page: id,
                title: titles[mode].into(),
                layout,
                offset: 0,
                total: TITLES.len() as u32,
                items: (0..TITLES.len()).map(|i| item("tile", i)).collect(),
            },
        });
    }
}

pub(super) fn results(out: &mut ViewResponse, query: &str) {
    let needle = query.to_lowercase();
    let before = out.components.len();
    out.components.extend(
        TITLES
            .iter()
            .enumerate()
            .filter(|(_, title)| title.to_lowercase().contains(&needle))
            .map(|(i, &title)| C::Row {
                id: format!("open-{i}"),
                label: title.into(),
                detail: "Details".into(),
            }),
    );
    if out.components.len() == before {
        out.label("No matching sample titles");
    }
}

pub(super) fn detail(out: &mut ViewResponse, i: usize, preview: bool) {
    let film = item("detail", i);
    out.components.push(C::FormScope {
        id: format!("detail-{i}-{}", usize::from(preview)),
    });
    out.components.push(C::Tabs {
        items: vec![
            ("info".into(), "Details".into()),
            ("preview".into(), "Simulated playback".into()),
        ],
        active: usize::from(preview),
    });
    out.components.push(C::TextBlock {
        id: "summary".into(),
        text: format!("{}\n{}", film.title, film.detail),
    });
    if preview {
        out.label("Playback action received. The player is unchanged.");
    } else {
        out.button(&format!("play-{i}"), "Simulate playback", true);
    }
    out.components.push(C::Choices {
        title: "More samples".into(),
        description: "Select a card to see its details.".into(),
        items: [
            ((i + 1) % TITLES.len(), "frames"),
            ((i + 2) % TITLES.len(), "tv"),
        ]
        .into_iter()
        .map(|(index, icon)| {
            let next = item("open", index);
            ActionChoice {
                id: next.id,
                title: next.title,
                description: next.detail,
                icon: icon.into(),
            }
        })
        .collect(),
    });
    out.components.push(C::ActionBar {
        items: vec![action("back", "Back")],
    });
}
