//! The connection graph on a canvas, and the small one on a profile.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use kesteral_core::graph::Layout;
use kesteral_core::models::{GraphData, Link};
use leptos::html;
use leptos::prelude::*;
use wasm_bindgen::prelude::*;
use web_sys::{CanvasRenderingContext2d, HtmlImageElement};

use crate::canvas::{self, Labels, View};
use crate::icons::IconName;
use crate::prefs::use_prefs;
use crate::ui::{initials, IconButton, PersonAvatar};
use crate::{api, dom};

const ZOOM: (f64, f64) = (0.04, 5.0);

struct Node {
    id: i64,
    name: String,
    photo: Option<String>,
    empty: bool,
}

struct Edge {
    id: i64,
    a: usize,
    b: usize,
    strength: i64,
    two_way: bool,
}

struct Colors {
    line: String,
    node: String,
    rim: String,
    text: String,
    muted: String,
    accent: String,
    back: String,
    font: String,
}

impl Colors {
    fn read() -> Self {
        Self {
            line: dom::token("--edge"),
            node: dom::token("--panel-raised"),
            rim: dom::token("--edge-strong"),
            text: dom::token("--text-body"),
            muted: dom::token("--text-muted"),
            accent: dom::token("--accent"),
            back: dom::token("--bg"),
            font: dom::token("--font"),
        }
    }
}

/// A chain of people and connections to point out.
#[derive(Clone, Default, PartialEq)]
pub struct Trail {
    pub people: Vec<i64>,
    pub links: Vec<i64>,
}

struct Scene {
    canvas: Option<web_sys::HtmlCanvasElement>,
    layout: Layout,
    nodes: Vec<Node>,
    index: HashMap<i64, usize>,
    edges: Vec<Edge>,
    view: View,
    /// Follows the layout until the user pans or zooms.
    fitting: bool,
    colors: Colors,
    hover: Option<usize>,
    near: HashSet<usize>,
    trail: Trail,
    photos: HashMap<String, HtmlImageElement>,
    drawing: bool,
    on_photo: Option<Closure<dyn Fn()>>,
}

type Shared = Rc<RefCell<Scene>>;

fn radius(layout: &Layout, i: usize) -> f64 {
    6.0 + (layout.degree(i) as f64).sqrt() * 2.2
}

impl Scene {
    fn size(&self) -> (f64, f64) {
        self.canvas.as_ref().map_or((1.0, 1.0), |c| (c.client_width() as f64, c.client_height() as f64))
    }

    fn at(&self, i: usize) -> (f64, f64) {
        let p = self.layout.pos[i];
        self.view.to_screen((p.0 as f64, p.1 as f64))
    }

    fn under(&self, at: (f64, f64)) -> Option<usize> {
        let w = self.view.to_world(at);
        let slack = 5.0 / self.view.scale;
        self.layout.nearest((w.0 as f32, w.1 as f32), |i| (radius(&self.layout, i) + slack) as f32)
    }

    fn set_hover(&mut self, i: Option<usize>) {
        self.hover = i;
        self.near = i.map_or_else(HashSet::new, |i| {
            self.edges.iter().filter(|e| e.a == i || e.b == i).map(|e| if e.a == i { e.b } else { e.a }).chain([i]).collect()
        });
    }

    /// Puts new data in, keeping everyone who was already there in place.
    fn replace(&mut self, data: GraphData) {
        let old: HashMap<i64, (f32, f32)> = self.nodes.iter().zip(&self.layout.pos).map(|(n, p)| (n.id, *p)).collect();
        self.index = data.people.iter().enumerate().map(|(i, p)| (p.id, i)).collect();
        self.edges = data
            .links
            .into_iter()
            .filter_map(|l| {
                Some(Edge { id: l.id, a: *self.index.get(&l.from)?, b: *self.index.get(&l.to)?, strength: l.strength, two_way: l.two_way })
            })
            .collect();
        let links: Vec<_> = self.edges.iter().map(|e| (e.a, e.b, e.strength)).collect();
        self.nodes = data.people.into_iter().map(|p| Node { id: p.id, name: p.name, photo: p.avatar_sha, empty: p.is_empty }).collect();
        self.layout = Layout::new(self.nodes.len(), &links);
        let mut kept = 0;
        for (n, p) in self.nodes.iter().zip(self.layout.pos.iter_mut()) {
            if let Some(q) = old.get(&n.id) {
                *p = *q;
                kept += 1;
            }
        }
        if kept > 0 {
            self.layout.wake(0.3);
        }
        self.set_hover(None);
        if dom::calm() {
            // Without motion: work out the result first, then show it.
            for _ in 0..400 {
                if self.layout.resting() {
                    break;
                }
                self.layout.step();
            }
        }
    }

    fn fit(&mut self) {
        let b = self.layout.bounds();
        self.view = View::fit((b.0 as f64, b.1 as f64, b.2 as f64, b.3 as f64), self.size(), 60.0, (ZOOM.0, 1.6));
    }

    fn draw(&mut self) {
        let Some((ctx, w, h)) = self.canvas.as_ref().and_then(canvas::begin) else { return };
        if self.fitting {
            self.fit();
        }
        let scale = self.view.scale;
        let spots: Vec<(f64, f64)> = (0..self.nodes.len()).map(|i| self.at(i)).collect();
        let trail_links: HashSet<i64> = self.trail.links.iter().copied().collect();
        let trail_people: HashSet<usize> = self.trail.people.iter().filter_map(|id| self.index.get(id).copied()).collect();
        let picking = self.hover.is_some() || !trail_people.is_empty();
        let bright = |e: &Edge| {
            trail_links.contains(&e.id) || self.hover.is_some_and(|x| e.a == x || e.b == x)
        };

        // All faint lines of one strength are a single stroke, which keeps thousands of them quick.
        ctx.set_stroke_style_str(&self.colors.line);
        ctx.set_global_alpha(if picking { 0.35 } else { 1.0 });
        for strength in 1..=5 {
            ctx.begin_path();
            for e in self.edges.iter().filter(|e| e.strength == strength && !bright(e)) {
                let (a, b) = (spots[e.a], spots[e.b]);
                if (a.0 < 0.0 && b.0 < 0.0) || (a.1 < 0.0 && b.1 < 0.0) || (a.0 > w && b.0 > w) || (a.1 > h && b.1 > h) {
                    continue;
                }
                ctx.move_to(a.0, a.1);
                ctx.line_to(b.0, b.1);
            }
            ctx.set_line_width((0.5 + strength as f64 * 0.4) * scale.clamp(0.5, 1.4));
            ctx.stroke();
        }
        ctx.set_global_alpha(1.0);
        ctx.set_stroke_style_str(&self.colors.accent);
        ctx.set_fill_style_str(&self.colors.accent);
        for e in self.edges.iter().filter(|e| bright(e)) {
            let (a, b) = (spots[e.a], spots[e.b]);
            ctx.begin_path();
            ctx.move_to(a.0, a.1);
            ctx.line_to(b.0, b.1);
            ctx.set_line_width(1.0 + e.strength as f64 * 0.5);
            ctx.stroke();
            if !e.two_way {
                arrow(&ctx, a, b, radius(&self.layout, e.b) * scale);
            }
        }

        for (i, n) in self.nodes.iter().enumerate() {
            let (x, y) = spots[i];
            let r = (radius(&self.layout, i) * scale).max(1.5);
            if x < -r || y < -r || x > w + r || y > h + r {
                continue;
            }
            let lit = self.near.contains(&i) || trail_people.contains(&i);
            ctx.set_global_alpha(if picking && !lit { 0.3 } else { 1.0 });
            ctx.begin_path();
            let _ = ctx.arc(x, y, r, 0.0, std::f64::consts::TAU);
            // Covers the lines behind it.
            ctx.set_fill_style_str(if n.empty { &self.colors.back } else { &self.colors.node });
            ctx.fill();
            let photo = n.photo.as_ref().filter(|_| r >= 9.0).and_then(|sha| photo(&mut self.photos, sha, self.on_photo.as_ref()));
            if let Some(img) = photo {
                ctx.save();
                ctx.clip();
                let _ = ctx.draw_image_with_html_image_element_and_dw_and_dh(&img, x - r, y - r, r * 2.0, r * 2.0);
                ctx.restore();
            } else if r >= 11.0 {
                ctx.set_fill_style_str(&self.colors.muted);
                ctx.set_font(&format!("600 {}px {}", (r * 0.75).round(), self.colors.font));
                ctx.set_text_align("center");
                ctx.set_text_baseline("middle");
                let _ = ctx.fill_text(&initials(&n.name), x, y + 0.5);
            }
            ctx.set_stroke_style_str(if lit { &self.colors.accent } else { &self.colors.rim });
            ctx.set_line_width(if lit { 2.0 } else { 1.0 });
            ctx.begin_path();
            let _ = ctx.arc(x, y, r, 0.0, std::f64::consts::TAU);
            ctx.stroke();
        }
        ctx.set_global_alpha(1.0);
        self.draw_names(&ctx, &spots, &trail_people, (w, h));
    }

    /// Names of the best connected people first, as many as fit without touching.
    fn draw_names(&self, ctx: &CanvasRenderingContext2d, spots: &[(f64, f64)], trail: &HashSet<usize>, (w, h): (f64, f64)) {
        const MOST: usize = 160;
        ctx.set_font(&format!("500 12px {}", self.colors.font));
        ctx.set_text_align("center");
        ctx.set_text_baseline("top");
        ctx.set_line_width(3.0);
        ctx.set_stroke_style_str(&self.colors.back);
        ctx.set_fill_style_str(&self.colors.text);
        let picking = self.hover.is_some() || !trail.is_empty();
        let mut order: Vec<usize> = (0..self.nodes.len())
            .filter(|i| {
                let (x, y) = spots[*i];
                x > 0.0 && y > 0.0 && x < w && y < h && (!picking || self.near.contains(i) || trail.contains(i))
            })
            .collect();
        order.sort_by_key(|i| std::cmp::Reverse((self.hover == Some(*i), trail.contains(i), self.layout.degree(*i))));
        let mut used = Labels::default();
        for i in order {
            if used.len() >= MOST {
                break;
            }
            let r = radius(&self.layout, i) * self.view.scale;
            let name = &self.nodes[i].name;
            let short: String = if name.chars().count() > 24 { name.chars().take(23).chain(['…']).collect() } else { name.clone() };
            let (x, y) = (spots[i].0, spots[i].1 + r + 4.0);
            let tw = ctx.measure_text(&short).map_or(60.0, |m| m.width());
            if used.fits(x - tw / 2.0 - 3.0, y, tw + 6.0, 14.0) {
                let _ = ctx.stroke_text(&short, x, y);
                let _ = ctx.fill_text(&short, x, y);
            }
        }
    }
}

/// Points along a one-way connection.
fn arrow(ctx: &CanvasRenderingContext2d, a: (f64, f64), b: (f64, f64), gap: f64) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = dx.hypot(dy).max(1.0);
    let (ux, uy) = (dx / len, dy / len);
    let (tx, ty) = (b.0 - ux * (gap + 2.0), b.1 - uy * (gap + 2.0));
    ctx.begin_path();
    ctx.move_to(tx, ty);
    ctx.line_to(tx - ux * 9.0 - uy * 4.0, ty - uy * 9.0 + ux * 4.0);
    ctx.line_to(tx - ux * 9.0 + uy * 4.0, ty - uy * 9.0 - ux * 4.0);
    ctx.fill();
}

/// The photo once it has arrived. The first call starts loading it.
fn photo(all: &mut HashMap<String, HtmlImageElement>, sha: &str, loaded: Option<&Closure<dyn Fn()>>) -> Option<HtmlImageElement> {
    if let Some(img) = all.get(sha) {
        return (img.complete() && img.natural_width() > 0).then(|| img.clone());
    }
    let img = HtmlImageElement::new().ok()?;
    img.set_onload(loaded.map(|c| c.as_ref().unchecked_ref()));
    img.set_src(&api::thumb_url(sha));
    all.insert(sha.to_string(), img);
    None
}

/// Draws on the next frame, and keeps going only while people are still moving.
fn schedule(scene: &Shared) {
    if std::mem::replace(&mut scene.borrow_mut().drawing, true) {
        return;
    }
    let scene = scene.clone();
    request_animation_frame(move || {
        let moving = {
            let mut s = scene.borrow_mut();
            s.drawing = false;
            if s.canvas.as_ref().is_none_or(|c| !c.is_connected()) {
                return;
            }
            if !s.layout.resting() {
                s.layout.step();
            }
            s.draw();
            !s.layout.resting()
        };
        if moving {
            schedule(&scene);
        }
    });
}

#[component]
pub fn GraphCanvas(
    #[prop(into)] data: Signal<GraphData>,
    #[prop(into)] trail: Signal<Trail>,
    /// Someone to move to the middle.
    #[prop(into)] focus: Signal<Option<i64>>,
    #[prop(into)] on_open: Callback<i64>,
) -> impl IntoView {
    let prefs = use_prefs();
    let node = NodeRef::<html::Canvas>::new();
    let scene: Shared = Rc::new(RefCell::new(Scene {
        canvas: None,
        layout: Layout::new(0, &[]),
        nodes: Vec::new(),
        index: HashMap::new(),
        edges: Vec::new(),
        view: View { x: 0.0, y: 0.0, scale: 1.0 },
        fitting: true,
        colors: Colors::read(),
        hover: None,
        near: HashSet::new(),
        trail: Trail::default(),
        photos: HashMap::new(),
        drawing: false,
        on_photo: None,
    }));
    let weak = Rc::downgrade(&scene);
    scene.borrow_mut().on_photo = Some(Closure::new(move || {
        if let Some(s) = weak.upgrade() {
            schedule(&s);
        }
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
                s.fitting = false;
                s.view = s.view.zoom_at(canvas::pointer(&e), canvas::wheel_factor(&e), ZOOM);
            }
            schedule(&b);
        });
    });
    let s = scene.clone();
    Effect::new(move |_| {
        s.borrow_mut().replace(data.get());
        schedule(&s);
    });
    let s = scene.clone();
    Effect::new(move |_| {
        s.borrow_mut().trail = trail.get();
        schedule(&s);
    });
    let s = scene.clone();
    Effect::new(move |_| {
        prefs.with(|p| p.theme);
        // The new theme's colors are there after the page has restyled.
        let s = s.clone();
        request_animation_frame(move || {
            s.borrow_mut().colors = Colors::read();
            schedule(&s);
        });
    });
    let s = scene.clone();
    Effect::new(move |_| {
        let Some(id) = focus.get() else { return };
        {
            let mut s = s.borrow_mut();
            let Some(&i) = s.index.get(&id) else { return };
            let p = s.layout.pos[i];
            s.fitting = false;
            s.view = s.view.centered_on((p.0 as f64, p.1 as f64), s.size(), s.view.scale.max(1.2));
            s.set_hover(Some(i));
        }
        schedule(&s);
    });

    // What the pointer is holding: a person, or the background; and whether it has moved.
    #[derive(Clone, Copy)]
    struct Grab {
        who: Option<usize>,
        last: (f64, f64),
        moved: bool,
    }
    let grab = Rc::new(RefCell::new(None::<Grab>));
    let (s, g) = (scene.clone(), grab.clone());
    let down = move |e: web_sys::PointerEvent| {
        if e.button() != 0 {
            return;
        }
        if let Some(c) = node.get_untracked() {
            let _ = c.set_pointer_capture(e.pointer_id());
        }
        let at = canvas::pointer(&e);
        *g.borrow_mut() = Some(Grab { who: s.borrow().under(at), last: at, moved: false });
    };
    let (s, g) = (scene.clone(), grab.clone());
    let motion = move |e: web_sys::PointerEvent| {
        let at = canvas::pointer(&e);
        let mut s_ref = s.borrow_mut();
        if let Some(g) = g.borrow_mut().as_mut() {
            let (dx, dy) = (at.0 - g.last.0, at.1 - g.last.1);
            if !g.moved && dx.hypot(dy) < 4.0 {
                return;
            }
            g.moved = true;
            g.last = at;
            s_ref.fitting = false;
            match g.who {
                Some(i) => {
                    let w = s_ref.view.to_world(at);
                    s_ref.layout.hold(Some((i, (w.0 as f32, w.1 as f32))));
                    s_ref.layout.wake(0.3);
                }
                None => {
                    s_ref.view.x += dx;
                    s_ref.view.y += dy;
                }
            }
        } else {
            let over = s_ref.under(at);
            if over == s_ref.hover {
                return;
            }
            s_ref.set_hover(over);
            if let Some(c) = &s_ref.canvas {
                let _ = web_sys::HtmlElement::style(c).set_property("cursor", if over.is_some() { "pointer" } else { "grab" });
            }
        }
        drop(s_ref);
        schedule(&s);
    };
    let (s, g) = (scene.clone(), grab.clone());
    let up = move |_: web_sys::PointerEvent| {
        let Some(g) = g.borrow_mut().take() else { return };
        s.borrow_mut().layout.hold(None);
        if let (Some(i), false) = (g.who, g.moved) {
            let id = s.borrow().nodes[i].id;
            on_open.run(id);
        }
    };
    let s = scene.clone();
    let leave = move |_: web_sys::PointerEvent| {
        s.borrow_mut().set_hover(None);
        schedule(&s);
    };
    let g = grab;
    let cancel = move |_: web_sys::PointerEvent| *g.borrow_mut() = None;

    let zoom = {
        let s = send_wrapper::SendWrapper::new(scene.clone());
        move |factor: f64| {
            {
                let mut s = s.borrow_mut();
                let (w, h) = s.size();
                s.fitting = false;
                s.view = s.view.zoom_at((w / 2.0, h / 2.0), factor, ZOOM);
            }
            schedule(&s);
        }
    };
    let fit = {
        let s = send_wrapper::SendWrapper::new(scene);
        move || {
            s.borrow_mut().fitting = true;
            schedule(&s);
        }
    };
    let zoom_out = zoom.clone();
    view! {
        <div class="canvas-box">
            <canvas
                node_ref=node
                aria-label="Graph of people and their connections. The list view shows the same information as text."
                role="img"
                on:pointerdown=down
                on:pointermove=motion
                on:pointerup=up
                on:pointercancel=cancel
                on:pointerleave=leave
            ></canvas>
            <div class="canvas-tools">
                <IconButton icon=IconName::Plus label="Zoom in" on_click=move || zoom(1.4) side="left" />
                <IconButton icon=IconName::Minus label="Zoom out" on_click=move || zoom_out(1.0 / 1.4) side="left" />
                <IconButton icon=IconName::Fit label="Show everyone" on_click=fit side="left" />
            </div>
        </div>
    }
}

/// Up to this many people fit around someone in the small graph.
const AROUND: usize = 10;

/// Someone in the middle with their closest connections around them.
#[component]
pub fn MiniGraph(name: String, photo: Option<String>, links: Vec<Link>) -> impl IntoView {
    let more = links.len().saturating_sub(AROUND);
    let shown: Vec<Link> = links.into_iter().take(AROUND).collect();
    let n = shown.len().max(1) as f64;
    let spots: Vec<(f64, f64)> = (0..shown.len())
        .map(|i| {
            let a = std::f64::consts::TAU * i as f64 / n - std::f64::consts::FRAC_PI_2;
            (50.0 + a.cos() * 37.0, 48.0 + a.sin() * 36.0)
        })
        .collect();
    let lines = shown.iter().zip(&spots).map(|(l, (x, y))| view! {
        <line x1="50" y1="48" x2=x.to_string() y2=y.to_string() stroke-width=(0.5 + l.strength as f64 * 0.5).to_string() vector-effect="non-scaling-stroke" />
    }).collect_view();
    let people = shown.iter().zip(&spots).map(|(l, (x, y))| {
        let about = if l.relation.is_empty() { l.other_name.clone() } else { format!("{}, {}", l.other_name, l.relation) };
        view! {
            <a class="mini-person" href=format!("/people/{}", l.other_id) style:left=format!("{x}%") style:top=format!("{y}%") aria-label=about.clone() title=about>
                <PersonAvatar name=l.other_name.clone() photo=l.other_avatar.clone() />
                <span>{l.other_name.split_whitespace().next().unwrap_or_default().to_string()}</span>
            </a>
        }
    }).collect_view();
    view! {
        <div class="mini-graph">
            <svg viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true">{lines}</svg>
            <span class="mini-person me" style:left="50%" style:top="48%"><PersonAvatar name=name photo=photo size="lg" /></span>
            {people}
            {(more > 0).then(|| view! { <span class="mini-more muted">{format!("and {more} more")}</span> })}
        </div>
    }
}
