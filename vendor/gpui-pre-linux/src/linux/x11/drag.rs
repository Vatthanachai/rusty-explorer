//! Rusty Explorer's addition (see VENDORED.md): the source's side of XDND, which GPUI's X11 layer does not have.
//!
//! The button that is held keeps the pointer's events coming to the window it was pressed in, wherever the pointer goes, so the drag
//! needs no grab of its own. The window under the pointer is told of each move and answers whether it takes the files; the next move
//! is told after that answer only, as the protocol asks.

use std::rc::Rc;
use std::time::Duration;

use calloop::timer::{TimeoutAction, Timer};
use gpui::{CursorStyle, FileDropEvent, PlatformInput};
use gpui_util::ResultExt as _;
use x11rb::connection::{Connection as _, RequestConnection as _};
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{
    self, AtomEnum, ChangeWindowAttributesAux, ClientMessageData, ClientMessageEvent, ConnectionExt as _, EventMask, KeyButMask,
    PropMode, SelectionNotifyEvent, SelectionRequestEvent,
};
use x11rb::wrapper::ConnectionExt as _;

use super::XcbAtoms;
use super::client::{X11Client, X11ClientState};
use crate::linux::{dnd_hint, raw_drag};

const VERSION: u32 = 5;
/// How long a window may take to answer once the button is up, and then to take the files.
const STATUS_WAIT: Duration = Duration::from_secs(3);
const FINISH_WAIT: Duration = Duration::from_secs(30);
const ESCAPE: u32 = 0xff1b;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    /// The button is held.
    Moving,
    /// The button is up, the window's answer to the last move is awaited.
    Released,
    /// The window is taking the files.
    Dropped,
    /// Given up with Escape, the button still held: its moves are nobody's.
    GivenUp,
    /// Over. What was dragged stays readable until the next drag.
    Over,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Target {
    window: xproto::Window,
    /// Who gets the messages for it (`XdndProxy`), mostly itself.
    messages_to: xproto::Window,
    version: u32,
}

#[derive(Clone, Copy, Debug)]
struct Place {
    x: i16,
    y: i16,
    time: u32,
    keys: u32,
}

pub(crate) struct Drag {
    number: u32,
    source: xproto::Window,
    uri_list: Vec<u8>,
    allowed: u32,
    done: Option<raw_drag::Done>,
    phase: Phase,
    target: Option<Target>,
    /// A move was told and not answered yet; the newest one since waits here.
    waiting: bool,
    next: Option<Place>,
    /// What the target would do with the files.
    effect: u32,
    time: u32,
}

/// Ctrl, Shift and Alt of a core or XInput modifier mask, as `dnd_hint` has them.
pub(crate) fn keys_of(mask: u32) -> u32 {
    let has = |m: KeyButMask, key: u32| if mask & u32::from(u16::from(m)) != 0 { key } else { 0 };
    has(KeyButMask::CONTROL, dnd_hint::CTRL) | has(KeyButMask::SHIFT, dnd_hint::SHIFT) | has(KeyButMask::MOD1, dnd_hint::ALT)
}

pub(crate) fn atom_of(effect: u32, atoms: &XcbAtoms) -> u32 {
    match effect {
        dnd_hint::COPY => atoms.XdndActionCopy,
        dnd_hint::MOVE => atoms.XdndActionMove,
        dnd_hint::LINK => atoms.XdndActionLink,
        _ => x11rb::NONE,
    }
}

pub(crate) fn effect_of(atom: u32, atoms: &XcbAtoms) -> u32 {
    let all = [dnd_hint::COPY, dnd_hint::MOVE, dnd_hint::LINK];
    all.into_iter().find(|e| atom_of(*e, atoms) == atom).unwrap_or(dnd_hint::NONE)
}

/// The effects the source window of a drag over us lists (none when it lists nothing).
pub(crate) fn listed_actions(state: &X11ClientState, source: xproto::Window) -> u32 {
    let list = property(state, source, state.atoms.XdndActionList);
    list.into_iter().fold(0, |all, atom| all | effect_of(atom, &state.atoms))
}

fn property(state: &X11ClientState, window: xproto::Window, name: u32) -> Vec<u32> {
    // (a window may be gone by the time it is asked)
    let reply = state.xcb_connection.get_property(false, window, name, AtomEnum::ANY, 0, 64);
    let reply = reply.ok().and_then(|cookie| cookie.reply().ok());
    reply.and_then(|r| r.value32().map(|all| all.collect())).unwrap_or_default()
}

/// The window at a place of the screen that takes drops, from the outermost (the window manager's frame) inwards.
fn target_at(state: &X11ClientState, x: i16, y: i16) -> Option<Target> {
    let conn = &state.xcb_connection;
    let root = conn.setup().roots.get(state.x_root_index)?.root;
    let mut window = root;
    for _ in 0..16 {
        window = conn.translate_coordinates(root, window, x, y).ok()?.reply().ok()?.child;
        if window == x11rb::NONE {
            return None;
        }
        // (a proxy counts only when it names itself as one: the property outlives a window that is gone)
        let proxy = property(state, window, state.atoms.XdndProxy).first().copied();
        let proxy = proxy.filter(|p| property(state, *p, state.atoms.XdndProxy).first() == Some(p));
        let messages_to = proxy.unwrap_or(window);
        if let Some(version) = property(state, messages_to, state.atoms.XdndAware).first() {
            return (*version >= 3).then_some(Target { window, messages_to, version: VERSION.min(*version) });
        }
    }
    None
}

fn send(state: &X11ClientState, to: Target, type_: u32, data: [u32; 5]) {
    let message = ClientMessageEvent {
        format: 32,
        window: to.window,
        type_,
        data: ClientMessageData::from(data),
        sequence: 0,
        response_type: xproto::CLIENT_MESSAGE_EVENT,
    };
    // (not checked: the window may be gone, which the next move finds out)
    let sent = state.xcb_connection.send_event(false, to.messages_to, EventMask::NO_EVENT, message);
    if let Ok(cookie) = sent {
        cookie.ignore_error();
    }
    state.xcb_connection.flush().log_err();
}

impl Drag {
    /// Tells the window at `at` of the move, and the one left behind that the files are gone.
    fn go(&mut self, state: &X11ClientState, at: Place) {
        self.time = at.time;
        if self.waiting {
            self.next = Some(at);
            return;
        }
        let target = target_at(state, at.x, at.y);
        if target != self.target {
            self.leave(state);
            self.target = target;
            if let Some(to) = target {
                let data = [self.source, to.version << 24, state.atoms.TextUriList, 0, 0];
                send(state, to, state.atoms.XdndEnter, data);
            }
        }
        if let Some(to) = self.target {
            // (without a key a copy is proposed; a file manager decides by itself, as ours does)
            let action = atom_of(dnd_hint::effect(at.keys, dnd_hint::COPY, self.allowed), &state.atoms);
            let place = (u32::from(at.x as u16) << 16) | u32::from(at.y as u16);
            send(state, to, state.atoms.XdndPosition, [self.source, 0, place, at.time, action]);
            self.waiting = true;
        }
    }

    fn leave(&mut self, state: &X11ClientState) {
        if let Some(to) = self.target.take() {
            send(state, to, state.atoms.XdndLeave, [self.source, 0, 0, 0, 0]);
        }
        self.effect = dnd_hint::NONE;
        self.waiting = false;
        self.next = None;
    }

    fn end(&mut self, effect: u32, phase: Phase) {
        self.phase = phase;
        if let Some(done) = self.done.take() {
            done.tell(Ok(effect));
        }
    }

    /// The button is up and the window has answered for that place. Gives how long it may now take.
    fn let_go(&mut self, state: &X11ClientState) -> Option<Duration> {
        match self.target {
            Some(to) if self.effect != dnd_hint::NONE => {
                send(state, to, state.atoms.XdndDrop, [self.source, 0, self.time, 0, 0]);
                self.phase = Phase::Dropped;
                Some(FINISH_WAIT)
            }
            _ => {
                self.leave(state);
                self.end(dnd_hint::NONE, Phase::Over);
                None
            }
        }
    }
}

impl X11Client {
    /// Begins a drag asked for with `raw_drag::start`.
    pub(crate) fn start_raw_drag(&self, request: raw_drag::Request) {
        let raw_drag::Request { uri_list, allowed, done } = request;
        let mut state = self.0.borrow_mut();
        match begin(&state, uri_list, allowed) {
            Err(error) => done.tell(Err(error)),
            Ok(None) => done.tell(Ok(dnd_hint::NONE)),
            Ok(Some((mut drag, at))) => {
                drag.done = Some(done);
                drag.go(&state, at);
                state.raw_drag = Some(drag);
                drop(state);
                self.show_drag_cursor();
            }
        }
    }

    /// Takes the events that belong to a drag of ours. `false`: the event is not one.
    pub(crate) fn raw_drag_event(&self, event: &Event) -> bool {
        let mut state = self.0.borrow_mut();
        let Some(mut drag) = state.raw_drag.take() else {
            return false;
        };
        let was = (drag.phase, drag.effect);
        let held = matches!(drag.phase, Phase::Moving | Phase::GivenUp);
        // (XInput's places are in 16.16 fixed point)
        let place = |x: i32, y: i32, time: u32, mods: u32| Place { x: (x >> 16) as i16, y: (y >> 16) as i16, time, keys: keys_of(mods) };
        let mut wait = None;
        let ours = match event {
            Event::XinputMotion(e) if held => {
                if drag.phase == Phase::Moving {
                    drag.go(&state, place(e.root_x, e.root_y, e.time, e.mods.effective));
                }
                true
            }
            Event::XinputButtonRelease(e) if held && matches!(e.detail, 1 | 3) => {
                if drag.phase == Phase::Moving {
                    // told once more where it is let go, so that the answer is for that place and for the keys held there
                    drag.go(&state, place(e.root_x, e.root_y, e.time, e.mods.effective));
                    if drag.target.is_some() {
                        drag.phase = Phase::Released;
                        wait = Some(STATUS_WAIT);
                    } else {
                        drag.end(dnd_hint::NONE, Phase::Over);
                    }
                } else {
                    drag.phase = Phase::Over;
                }
                true
            }
            Event::KeyPress(e) if drag.phase == Phase::Moving => {
                if state.xkb.key_get_one_sym(e.detail.into()).raw() == ESCAPE {
                    drag.leave(&state);
                    drag.end(dnd_hint::NONE, Phase::GivenUp);
                }
                true
            }
            Event::ClientMessage(e) if e.window == drag.source && e.type_ == state.atoms.XdndStatus => {
                let [from, flags, _, _, action] = e.data.as_data32();
                if drag.target.is_some_and(|t| t.window == from) && matches!(drag.phase, Phase::Moving | Phase::Released) {
                    drag.waiting = false;
                    drag.effect = match (flags & 1 != 0, effect_of(action, &state.atoms) & drag.allowed) {
                        (false, _) => dnd_hint::NONE,
                        // (an action of its own kind: the files are read, nothing more)
                        (true, dnd_hint::NONE) => dnd_hint::COPY,
                        (true, effect) => effect,
                    };
                    if let Some(at) = drag.next.take() {
                        drag.go(&state, at);
                        if drag.phase == Phase::Released && drag.target.is_none() {
                            drag.end(dnd_hint::NONE, Phase::Over);
                        }
                    } else if drag.phase == Phase::Released {
                        wait = drag.let_go(&state);
                    }
                }
                true
            }
            Event::ClientMessage(e) if e.window == drag.source && e.type_ == state.atoms.XdndFinished => {
                let [from, flags, ..] = e.data.as_data32();
                if drag.phase == Phase::Dropped && drag.target.is_some_and(|t| t.window == from) {
                    // (an older window does not say whether it took them)
                    let refused = drag.target.is_some_and(|t| t.version >= 5) && flags & 1 == 0;
                    drag.end(if refused { dnd_hint::NONE } else { drag.effect }, Phase::Over);
                }
                true
            }
            Event::SelectionRequest(e) if e.selection == state.atoms.XdndSelection => {
                answer(&state, &drag, e).log_err();
                true
            }
            _ => false,
        };
        let (number, source, now) = (drag.number, drag.source, (drag.phase, drag.effect));
        state.raw_drag = Some(drag);
        let handle = state.loop_handle.clone();
        drop(state);

        if let Some(wait) = wait {
            let client = Rc::downgrade(&self.0);
            let timer = handle.insert_source(Timer::from_duration(wait), move |_, _, _| {
                if let Some(client) = client.upgrade() {
                    X11Client(client).drag_waited(number, now.0);
                }
                TimeoutAction::Drop
            });
            timer.map_err(|e| anyhow::anyhow!("{e}")).log_err();
        }
        if was != now {
            self.show_drag_cursor();
        }
        if was.0 != now.0 && now.0 == Phase::Over {
            self.drag_ended(source);
        }
        ours
    }

    /// A window that did not answer in time: the drag goes no further.
    fn drag_waited(&self, number: u32, phase: Phase) {
        let mut state = self.0.borrow_mut();
        let Some(mut drag) = state.raw_drag.take() else { return };
        let late = drag.number == number && drag.phase == phase;
        if late {
            log::warn!("drag: the window under the pointer did not answer ({phase:?})");
            let effect = if phase == Phase::Dropped { drag.effect } else { dnd_hint::NONE };
            if phase == Phase::Released {
                drag.leave(&state);
            }
            drag.end(effect, Phase::Over);
        }
        let source = drag.source;
        state.raw_drag = Some(drag);
        drop(state);
        if late {
            self.show_drag_cursor();
            self.drag_ended(source);
        }
    }

    fn drag_ended(&self, source: xproto::Window) {
        if let Some(window) = self.get_window(source) {
            window.handle_input(PlatformInput::FileDrop(FileDropEvent::Ended));
        }
    }

    /// The pointer during the drag: it is the cursor of the window the button was pressed in.
    fn show_drag_cursor(&self) {
        let mut state = self.0.borrow_mut();
        let Some((source, phase, effect)) = state.raw_drag.as_ref().map(|d| (d.source, d.phase, d.effect)) else {
            return;
        };
        let style = match (phase, effect) {
            (Phase::Moving | Phase::Released, dnd_hint::NONE) => CursorStyle::OperationNotAllowed,
            (Phase::Moving | Phase::Released, dnd_hint::COPY) => CursorStyle::DragCopy,
            (Phase::Moving | Phase::Released, dnd_hint::LINK) => CursorStyle::DragLink,
            (Phase::Moving | Phase::Released, _) => CursorStyle::ClosedHand,
            _ => state.cursor_styles.get(&source).copied().unwrap_or(CursorStyle::Arrow),
        };
        let Some(cursor) = state.get_cursor_icon(style) else { return };
        let look = ChangeWindowAttributesAux::new().cursor(cursor);
        if let Ok(cookie) = state.xcb_connection.change_window_attributes(source, &look) {
            cookie.ignore_error();
        }
        state.xcb_connection.flush().log_err();
    }
}

/// `None` when the button is up again: no drag then.
fn begin(state: &X11ClientState, uri_list: Vec<u8>, allowed: u32) -> anyhow::Result<Option<(Drag, Place)>> {
    let conn = &state.xcb_connection;
    let root = conn.setup().roots.get(state.x_root_index).map(|s| s.root);
    let (Some(root), Some(source)) = (root, state.pressed_window.filter(|w| state.windows.contains_key(w))) else {
        anyhow::bail!("no button was pressed in a window of ours");
    };
    // (the list goes over in one piece)
    anyhow::ensure!(uri_list.len() + 1024 < conn.maximum_request_bytes(), "too many files for one drag");
    let pointer = conn.query_pointer(root)?.reply()?;
    let mask = u16::from(pointer.mask);
    if mask & (u16::from(KeyButMask::BUTTON1) | u16::from(KeyButMask::BUTTON3)) == 0 {
        return Ok(None);
    }
    let actions: Vec<u32> = [dnd_hint::COPY, dnd_hint::MOVE, dnd_hint::LINK]
        .into_iter()
        .filter(|e| allowed & e != 0)
        .map(|e| atom_of(e, &state.atoms))
        .collect();
    conn.change_property32(PropMode::REPLACE, source, state.atoms.XdndActionList, AtomEnum::ATOM, &actions)?.check()?;
    conn.set_selection_owner(source, state.atoms.XdndSelection, x11rb::CURRENT_TIME)?.check()?;
    let number = state.raw_drag.as_ref().map_or(0, |d| d.number.wrapping_add(1));
    let at = Place { x: pointer.root_x, y: pointer.root_y, time: x11rb::CURRENT_TIME, keys: keys_of(mask.into()) };
    let drag = Drag {
        number,
        source,
        uri_list,
        allowed,
        done: None,
        phase: Phase::Moving,
        target: None,
        waiting: false,
        next: None,
        effect: dnd_hint::NONE,
        time: at.time,
    };
    Ok(Some((drag, at)))
}

/// Gives the window that takes the files their list.
fn answer(state: &X11ClientState, drag: &Drag, asked: &SelectionRequestEvent) -> anyhow::Result<()> {
    let conn = &state.xcb_connection;
    // (an old way of asking names no property: the target's name is used then)
    let property = if asked.property == x11rb::NONE { asked.target } else { asked.property };
    let given = if asked.target == state.atoms.TextUriList {
        conn.change_property8(PropMode::REPLACE, asked.requestor, property, asked.target, &drag.uri_list)?.check().is_ok()
    } else if asked.target == state.atoms.TARGETS {
        let all = [state.atoms.TARGETS, state.atoms.TextUriList];
        conn.change_property32(PropMode::REPLACE, asked.requestor, property, AtomEnum::ATOM, &all)?.check().is_ok()
    } else {
        false
    };
    let told = SelectionNotifyEvent {
        response_type: xproto::SELECTION_NOTIFY_EVENT,
        sequence: 0,
        time: asked.time,
        requestor: asked.requestor,
        selection: asked.selection,
        target: asked.target,
        property: if given { property } else { x11rb::NONE },
    };
    conn.send_event(false, asked.requestor, EventMask::NO_EVENT, told)?.ignore_error();
    conn.flush()?;
    Ok(())
}
