//! Map: every place with coordinates, on a world map that's built into the app.

use std::cell::RefCell;
use std::rc::Rc;

use kesteral_core::fields;
use kesteral_core::models::{MapPin, PinSource};
use kesteral_core::fuzzy;
use leptos::html;
use leptos::prelude::*;
use leptos_router::hooks::use_query_map;
use web_sys::Path2d;

use super::PageHead;
use crate::app::{load, show};
use crate::canvas::{self, Labels, View};
use crate::icons::IconName;
use crate::prefs::use_prefs;
use crate::ui::{Empty, FilterBox, IconButton, PersonAvatar, VirtualList};
use crate::{api, dom};

const LAND: &[u8] = include_bytes!("../../assets/map/land.bin");
const BORDERS: &[u8] = include_bytes!("../../assets/map/borders.bin");
const CITIES: &str = include_str!("../../assets/map/cities.tsv");
const ZOOM: (f64, f64) = (300.0, 400_000.0);
/// Pins closer than this many pixels share one marker.
const CLUSTER: f64 = 26.0;

/// Web Mercator, with the whole world between 0 and 1.
fn project(lat: f64, lon: f64) -> (f64, f64) {
    let s = lat.clamp(-84.0, 84.0).to_radians().sin();
    ((lon + 180.0) / 360.0, 0.5 - ((1.0 + s) / (1.0 - s)).ln() / (4.0 * std::f64::consts::PI))
}

/// Shapes are stored as a point count followed by (lon, lat) in hundredths of a degree.
fn shapes(data: &[u8]) -> Vec<Vec<(f64, f64)>> {
    let mut nums = data.as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b));
    let mut out = Vec::new();
    while let Some(n) = nums.next() {
        let n = n as u16 as usize;
        let ring: Vec<_> = (0..n).filter_map(|_| Some((nums.next()?, nums.next()?))).map(|(lon, lat)| project(lat as f64 / 100.0, lon as f64 / 100.0)).collect();
        out.push(ring);
    }
    out
}

fn outline(data: &[u8], close: bool) -> Option<Path2d> {
    let path = Path2d::new().ok()?;
    for ring in shapes(data) {
        for (i, (x, y)) in ring.into_iter().enumerate() {
            if i == 0 { path.move_to(x, y) } else { path.line_to(x, y) }
        }
        if close {
            path.close_path();
        }
    }
    Some(path)
}

struct City {
    rank: i32,
    name: &'static str,
    at: (f64, f64),
}

fn cities() -> Vec<City> {
    let parse = |l: &'static str| {
        let mut f = l.split('\t');
        Some(City { rank: f.next()?.trim().parse().ok()?, name: f.next()?, at: project(f.next()?.trim().parse().ok()?, f.next()?.trim().parse().ok()?) })
    };
    let mut all: Vec<City> = CITIES.lines().filter_map(parse).collect();
    all.sort_by_key(|c| c.rank);
    all
}

struct Scene {
    canvas: Option<web_sys::HtmlCanvasElement>,
    land: Option<Path2d>,
    borders: Option<Path2d>,
    cities: Vec<City>,
    pins: Vec<(f64, f64)>,
    /// Markers as drawn last: middle on screen, and the pins under it.
    markers: Vec<((f64, f64), Vec<usize>)>,
    chosen: Vec<usize>,
    view: View,
    placed: bool,
    drawing: bool,
}

type Shared = Rc<RefCell<Scene>>;

/// Groups pins that would overlap at this zoom.
fn group(spots: &[(f64, f64)]) -> Vec<((f64, f64), Vec<usize>)> {
    let mut out: Vec<((f64, f64), Vec<usize>)> = Vec::new();
    for (i, p) in spots.iter().enumerate() {
        match out.iter_mut().find(|m| (m.0 .0 - p.0).hypot(m.0 .1 - p.1) < CLUSTER) {
            Some(m) => m.1.push(i),
            None => out.push((*p, vec![i])),
        }
    }
    out
}

impl Scene {
    fn size(&self) -> (f64, f64) {
        self.canvas.as_ref().map_or((1.0, 1.0), |c| (c.client_width() as f64, c.client_height() as f64))
    }

    fn fit(&mut self) {
        let b = self.pins.iter().fold(None, |b: Option<(f64, f64, f64, f64)>, p| {
            Some(b.map_or((p.0, p.1, p.0, p.1), |b| (b.0.min(p.0), b.1.min(p.1), b.2.max(p.0), b.3.max(p.1))))
        });
        self.view = View::fit(b.unwrap_or((0.0, 0.15, 1.0, 0.75)), self.size(), 70.0, (ZOOM.0, 9000.0));
    }

    fn draw(&mut self) {
        let Some((ctx, w, h)) = self.canvas.as_ref().and_then(canvas::begin) else { return };
        if !self.placed && w > 1.0 {
            self.fit();
            self.placed = true;
        }
        let v = self.view;
        ctx.save();
        let _ = ctx.translate(v.x, v.y);
        let _ = ctx.scale(v.scale, v.scale);
        ctx.set_fill_style_str(&dom::token("--map-land"));
        ctx.set_stroke_style_str(&dom::token("--edge-strong"));
        ctx.set_line_width(1.0 / v.scale);
        if let Some(land) = &self.land {
            ctx.fill_with_path_2d(land);
            ctx.stroke_with_path(land);
        }
        ctx.set_stroke_style_str(&dom::token("--edge"));
        if let Some(b) = &self.borders {
            ctx.stroke_with_path(b);
        }
        ctx.restore();

        let font = dom::token("--font");
        let accent = dom::token("--accent");
        let mut labels = Labels::default();
        let spots: Vec<_> = self.pins.iter().map(|p| v.to_screen(*p)).collect();
        self.markers = group(&spots);
        for ((x, y), who) in &self.markers {
            labels.fits(x - 12.0, y - 12.0, 24.0, 24.0);
            let _ = who;
        }
        // Bigger places first; smaller ones as you zoom in.
        let detail = ((v.scale / 900.0).log2() * 1.6).max(0.0) as i32;
        ctx.set_font(&format!("400 11px {font}"));
        ctx.set_text_baseline("middle");
        ctx.set_fill_style_str(&dom::token("--text-muted"));
        for c in self.cities.iter().filter(|c| c.rank <= detail) {
            let (x, y) = v.to_screen(c.at);
            if x < 0.0 || y < 0.0 || x > w || y > h {
                continue;
            }
            let tw = ctx.measure_text(c.name).map_or(40.0, |m| m.width());
            if labels.fits(x - 3.0, y - 7.0, tw + 12.0, 14.0) {
                ctx.fill_rect(x - 1.5, y - 1.5, 3.0, 3.0);
                let _ = ctx.fill_text(c.name, x + 6.0, y);
            }
        }

        ctx.set_text_align("center");
        ctx.set_font(&format!("600 11px {font}"));
        for ((x, y), who) in &self.markers {
            let on = who.iter().any(|i| self.chosen.contains(i));
            let r = if who.len() > 1 { 11.0 } else { 6.0 } + if on { 3.0 } else { 0.0 };
            ctx.begin_path();
            let _ = ctx.arc(*x, *y, r, 0.0, std::f64::consts::TAU);
            ctx.set_fill_style_str(&dom::token("--marker"));
            ctx.fill();
            ctx.set_stroke_style_str(if on { &accent } else { "transparent" });
            ctx.set_line_width(2.0);
            ctx.begin_path();
            let _ = ctx.arc(*x, *y, r + 3.0, 0.0, std::f64::consts::TAU);
            ctx.stroke();
            if who.len() > 1 {
                ctx.set_fill_style_str(&dom::token("--on-accent"));
                let _ = ctx.fill_text(&who.len().to_string(), *x, *y + 0.5);
            }
        }
        ctx.set_text_align("start");
    }
}

fn schedule(scene: &Shared) {
    if std::mem::replace(&mut scene.borrow_mut().drawing, true) {
        return;
    }
    let scene = scene.clone();
    request_animation_frame(move || {
        let mut s = scene.borrow_mut();
        s.drawing = false;
        if s.canvas.as_ref().is_some_and(|c| c.is_connected()) {
            s.draw();
        }
    });
}

#[component]
pub fn MapPage() -> impl IntoView {
    let data = load(api::map_pins);
    view! {
        <PageHead title="Map" />
        {show(data, |pins: Vec<MapPin>| view! { <WorldMap pins=pins /> })}
    }
}

#[component]
fn WorldMap(pins: Vec<MapPin>) -> impl IntoView {
    let prefs = use_prefs();
    let query = use_query_map();
    let node = NodeRef::<html::Canvas>::new();
    let chosen = RwSignal::new(Vec::<usize>::new());
    let filter = RwSignal::new(String::new());
    let none = pins.is_empty();
    let scene: Shared = Rc::new(RefCell::new(Scene {
        canvas: None,
        land: outline(LAND, true),
        borders: outline(BORDERS, false),
        cities: cities(),
        pins: pins.iter().map(|p| project(p.lat, p.lon)).collect(),
        markers: Vec::new(),
        chosen: Vec::new(),
        view: View { x: 0.0, y: 0.0, scale: 1000.0 },
        placed: false,
        drawing: false,
    }));

    let s = scene.clone();
    Effect::new(move |_| {
        let Some(c) = node.get() else { return };
        s.borrow_mut().canvas = Some(c.clone());
        let (a, b) = (s.clone(), s.clone());
        dom::on_resize(&c, move || schedule(&a));
        dom::listen::<web_sys::WheelEvent>(&c, "wheel", move |e| {
            e.prevent_default();
            {
                let mut s = b.borrow_mut();
                s.view = s.view.zoom_at(canvas::pointer(&e), canvas::wheel_factor(&e) , ZOOM);
            }
            schedule(&b);
        });
    });
    let s = scene.clone();
    Effect::new(move |_| {
        prefs.with(|p| p.theme);
        s.borrow_mut().chosen = chosen.get();
        let s = s.clone();
        request_animation_frame(move || schedule(&s));
    });

    let go_to = {
        let s = send_wrapper::SendWrapper::new(scene.clone());
        move |at: (f64, f64)| {
            {
                let mut s = s.borrow_mut();
                let scale = s.view.scale.max(9000.0);
                s.view = s.view.centered_on(at, s.size(), scale);
                s.placed = true;
            }
            schedule(&s);
        }
    };
    // Opened from a profile: go straight to that place.
    if let Some((lat, lon)) = query.with_untracked(|q| q.get("at")).and_then(|a| fields::parse_coords(&a)) {
        let near = pins.iter().enumerate().filter(|(_, p)| (p.lat - lat).abs() < 1e-4 && (p.lon - lon).abs() < 1e-4).map(|(i, _)| i).collect();
        chosen.set(near);
        let go = go_to.clone();
        Effect::new(move |_| {
            if node.get().is_some() {
                let go = go.clone();
                request_animation_frame(move || go(project(lat, lon)));
            }
        });
    }

    let grab = Rc::new(RefCell::new(None::<((f64, f64), bool)>));
    let g = grab.clone();
    let down = move |e: web_sys::PointerEvent| {
        if let Some(c) = node.get_untracked() {
            let _ = c.set_pointer_capture(e.pointer_id());
        }
        *g.borrow_mut() = Some((canvas::pointer(&e), false));
    };
    let (s, g) = (scene.clone(), grab.clone());
    let motion = move |e: web_sys::PointerEvent| {
        let at = canvas::pointer(&e);
        let mut s_ref = s.borrow_mut();
        match g.borrow_mut().as_mut() {
            Some((last, moved)) => {
                let (dx, dy) = (at.0 - last.0, at.1 - last.1);
                if !*moved && dx.hypot(dy) < 4.0 {
                    return;
                }
                (*last, *moved) = (at, true);
                s_ref.view.x += dx;
                s_ref.view.y += dy;
            }
            None => {
                let over = s_ref.markers.iter().any(|m| (m.0 .0 - at.0).hypot(m.0 .1 - at.1) < 14.0);
                if let Some(c) = &s_ref.canvas {
                    let _ = web_sys::HtmlElement::style(c).set_property("cursor", if over { "pointer" } else { "grab" });
                }
                return;
            }
        }
        drop(s_ref);
        schedule(&s);
    };
    let (s, g) = (scene.clone(), grab);
    let up = move |e: web_sys::PointerEvent| {
        let Some((_, moved)) = g.borrow_mut().take() else { return };
        if !moved {
            let at = canvas::pointer(&e);
            let hit = s.borrow().markers.iter().find(|m| (m.0 .0 - at.0).hypot(m.0 .1 - at.1) < 14.0).map(|m| m.1.clone());
            filter.set(String::new());
            chosen.set(hit.unwrap_or_default());
        }
    };

    let zoom = {
        let s = send_wrapper::SendWrapper::new(scene.clone());
        move |f: f64| {
            {
                let mut s = s.borrow_mut();
                let (w, h) = s.size();
                s.view = s.view.zoom_at((w / 2.0, h / 2.0), f, ZOOM);
            }
            schedule(&s);
        }
    };
    let zoom_out = zoom.clone();
    let fit = {
        let s = send_wrapper::SendWrapper::new(scene);
        move || {
            s.borrow_mut().fit();
            schedule(&s);
        }
    };

    let pins: Vec<(usize, MapPin)> = pins.into_iter().enumerate().collect();
    let listed = Memo::new(move |_| {
        let c = chosen.get();
        let some: Vec<(usize, MapPin)> = pins.iter().filter(|(i, _)| c.is_empty() || c.contains(i)).cloned().collect();
        fuzzy::rank(&filter.read(), some, |(_, p)| vec![p.person.name.as_str(), p.label.as_str()])
    });
    view! {
        <div class="explorer">
            <section class="panel explorer-view">
                <div class="canvas-box">
                    <canvas node_ref=node role="img" aria-label="World map with the places you've saved. The list beside it shows the same places as text."
                        on:pointerdown=down on:pointermove=motion on:pointerup=up></canvas>
                    <div class="canvas-tools">
                        <IconButton icon=IconName::Plus label="Zoom in" side="left" on_click=move || zoom(1.8) />
                        <IconButton icon=IconName::Minus label="Zoom out" side="left" on_click=move || zoom_out(1.0 / 1.8) />
                        <IconButton icon=IconName::Fit label="Show every place" side="left" on_click=fit />
                    </div>
                </div>
            </section>
            <aside class="stack">
                <section class="panel">
                    {if none {
                        view! { <Empty icon=IconName::Map text="No places yet. Add coordinates to someone's location, or a photo that saved where it was taken." /> }.into_any()
                    } else {
                        let go_to = go_to.clone();
                        view! {
                            <header class="panel-head">
                                <FilterBox value=filter hint="Filter by person or place" />
                                <Show when=move || !chosen.with(Vec::is_empty)>
                                    <button class="link-btn" on:click=move |_| chosen.set(Vec::new())>"Show all"</button>
                                </Show>
                            </header>
                            <div class="side-scroll content">
                                <VirtualList items=listed height=53.0 render=move |(i, p): (usize, MapPin)| {
                                    let go = go_to.clone();
                                    let at = project(p.lat, p.lon);
                                    let what = match p.source {
                                        PinSource::Location => "",
                                        PinSource::PastLocation => "Used to live here: ",
                                        PinSource::Photo => "Photo: ",
                                    };
                                    view! {
                                        <div class="row">
                                            <a href=format!("/people/{}", p.person.id) aria-label=format!("Open {}", p.person.name)>
                                                <PersonAvatar name=p.person.name.clone() photo=p.avatar_sha />
                                            </a>
                                            <button class="row-main plain" on:click=move |_| { chosen.set(vec![i]); go(at) }>
                                                <span class="row-title">{p.person.name}</span>
                                                <span class="row-sub">{format!("{what}{}", p.label)}</span>
                                            </button>
                                        </div>
                                    }
                                } />
                            </div>
                        }.into_any()
                    }}
                </section>
            </aside>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_built_in_map_reads_correctly() {
        assert_eq!(shapes(LAND).len(), 128);
        assert_eq!(shapes(BORDERS).len(), 333);
        assert_eq!(cities().len(), CITIES.lines().filter(|l| !l.is_empty()).count());
        let inside = |(x, y): &(f64, f64)| (0.0..=1.0).contains(x) && (-0.01..=1.01).contains(y);
        assert!(shapes(LAND).iter().flatten().all(inside));
        assert!(cities().iter().all(|c| inside(&c.at)));
    }

    #[test]
    fn projection_and_grouping() {
        let (x, y) = project(0.0, 0.0);
        assert!((x - 0.5).abs() < 1e-9 && (y - 0.5).abs() < 1e-9);
        assert!(project(60.0, 10.0).1 < project(40.0, 10.0).1, "north is up");
        let g = group(&[(0.0, 0.0), (5.0, 5.0), (100.0, 0.0)]);
        assert_eq!(g.iter().map(|m| m.1.len()).collect::<Vec<_>>(), [2, 1]);
    }
}
