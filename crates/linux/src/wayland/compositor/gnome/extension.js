import Clutter from 'gi://Clutter';
import Cogl from 'gi://Cogl';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Meta from 'gi://Meta';
import Shell from 'gi://Shell';
import St from 'gi://St';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
import {PACKAGE_VERSION} from 'resource:///org/gnome/shell/misc/config.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as PanelMenu from 'resource:///org/gnome/shell/ui/panelMenu.js';
import * as PopupMenu from 'resource:///org/gnome/shell/ui/popupMenu.js';

const BUS_NAME = 'org.pith.Shell';
const OBJECT_PATH = '/org/pith/Shell';
const APP_NAME = 'org.pith.Pith';
const APP_PATH = '/org/pith/Pith';
const APP_INTERFACE = 'org.pith.Pith';
const APP_PRESS = 'Press';
const APP_ACTIVATE = 'Activate';
const FOCUSED_CHANGED = 'FocusedChanged';
const PANEL_ROLE = 'pith';
const PANEL_TITLE = 'Pith';
const MAX_MENU_ITEMS = 32;
const MAX_MENU_LABEL = 120;
const MENU_COMMAND = 0;
const MENU_INFO = 1;
const MENU_SEPARATOR = 2;
const MENU_CHECK = 3;
const GEOMETRY_SIGNALS = ['position-changed', 'size-changed'];
const MAX_GRABS = 16;
const MAX_WIDTH = 4096;
const MAX_HEIGHT = 512;
const MAX_FUNCTION_KEY = 24;
const BYTES_PER_PIXEL = 4;
const CONTEXT_BACKEND_FROM = 48;
const TAB = 'Tab';
const CONTROL = 'Control_L';
const ALT = 'Alt_L';
const MODIFIERS = new Map([
    ['<Control>', CONTROL],
    ['<Shift>', 'Shift_L'],
    ['<Alt>', ALT],
]);
const TAB_SIGNATURE = `+${TAB}`;
const NAMED_KEYS = new Set([TAB, 'Right', 'Escape']);
const ALT_RESERVED_KEYS = new Set([TAB, 'Escape', 'F4']);

const INTERFACE = `
<node>
  <interface name="${BUS_NAME}">
    <method name="Grab">
      <arg type="s" direction="in" name="accelerator"/>
      <arg type="i" direction="in" name="id"/>
      <arg type="b" direction="out" name="grabbed"/>
    </method>
    <method name="Ungrab">
      <arg type="i" direction="in" name="id"/>
    </method>
    <method name="Press">
      <arg type="s" direction="in" name="key"/>
      <arg type="as" direction="in" name="modifiers"/>
    </method>
    <method name="Show">
      <arg type="i" direction="in" name="x"/>
      <arg type="i" direction="in" name="y"/>
      <arg type="i" direction="in" name="width"/>
      <arg type="i" direction="in" name="height"/>
      <arg type="ay" direction="in" name="pixels"/>
    </method>
    <method name="Hide"/>
    <method name="Focused">
      <arg type="i" direction="out" name="x"/>
      <arg type="i" direction="out" name="y"/>
      <arg type="i" direction="out" name="width"/>
      <arg type="i" direction="out" name="height"/>
    </method>
    <method name="Version">
      <arg type="u" direction="out" name="version"/>
    </method>
    <method name="SetMenu">
      <arg type="a(subb)" direction="in" name="items"/>
    </method>
    <signal name="FocusedChanged"/>
  </interface>
</node>`;

const shellMajor = () => Number.parseInt(PACKAGE_VERSION.split('.')[0], 10);

const backend = () => shellMajor() >= CONTEXT_BACKEND_FROM
    ? global.stage.context.get_backend()
    : Clutter.get_default_backend();

const failure = (invocation, code, message) => {
    invocation.return_error_literal(Gio.DBusError, code, message);
};

const isFunctionKey = key => {
    const number = Number(key.slice(1));
    return key.startsWith('F') && Number.isInteger(number) && number >= 1 && number <= MAX_FUNCTION_KEY;
};

const typesText = key => key === 'space' || (key.length === 1 &&
    ((key >= 'a' && key <= 'z') || (key >= '0' && key <= '9')));

const signature = (key, modifiers) => `${[...modifiers].sort().join('+')}+${key}`;

const safe = (key, modifiers) => {
    if (modifiers.includes(CONTROL) && modifiers.includes(ALT))
        return false;
    if (modifiers.includes(ALT) && ALT_RESERVED_KEYS.has(key))
        return false;
    if (NAMED_KEYS.has(key) || isFunctionKey(key))
        return true;
    return typesText(key) && (modifiers.includes(CONTROL) || modifiers.includes(ALT));
};

const parseAccelerator = accelerator => {
    const modifiers = [];
    let rest = accelerator;
    while (rest.startsWith('<')) {
        const end = rest.indexOf('>');
        const name = end < 0 ? undefined : MODIFIERS.get(rest.slice(0, end + 1));
        if (!name || modifiers.includes(name))
            return null;
        modifiers.push(name);
        rest = rest.slice(end + 1);
    }
    return safe(rest, modifiers) ? {key: rest, modifiers} : null;
};

const clientRect = window => typeof window.get_client_content_rect === 'function'
    ? window.get_client_content_rect()
    : legacyClientRect(window);

const legacyClientRect = window => {
    const frame = window.get_frame_rect();
    return window.is_client_decorated() ? frame : window.frame_rect_to_client_rect(frame);
};

class Service {
    constructor(version) {
        this._version = version;
        this._grabs = new Map();
        this._released = new Set();
        this._owner = null;
        this._button = null;
        this._followed = null;
        this._geometry = [];
        this._actor = new St.Widget({reactive: false, can_focus: false, visible: false});
        Main.layoutManager.uiGroup.add_child(this._actor);
        const seat = backend().get_default_seat();
        this._keyboard = seat.create_virtual_device(Clutter.InputDeviceType.KEYBOARD_DEVICE);
        this._activated = global.display.connect('accelerator-activated', (display, action) => {
            this._activate(action);
        });
        this._overview = Main.overview.connect('showing', () => this._hide());
        this._export = Gio.DBusExportedObject.wrapJSObject(INTERFACE, this);
        this._export.export(Gio.DBus.session, OBJECT_PATH);
        this._name = Gio.bus_own_name_on_connection(
            Gio.DBus.session, BUS_NAME, Gio.BusNameOwnerFlags.NONE, null, null);
        this._watch = Gio.bus_watch_name(Gio.BusType.SESSION, APP_NAME, Gio.BusNameWatcherFlags.NONE,
            (connection, name, owner) => this._appeared(owner), () => this._vanished());
        this._focus = global.display.connect('notify::focus-window', () => this._follow());
        this._follow();
    }

    destroy() {
        Gio.bus_unown_name(this._name);
        this._export.unexport();
        Main.overview.disconnect(this._overview);
        global.display.disconnect(this._activated);
        global.display.disconnect(this._focus);
        this._unfollow();
        Gio.bus_unwatch_name(this._watch);
        this._vanished();
        this._actor.destroy();
        this._keyboard = null;
    }

    _appeared(owner) {
        if (this._owner !== owner)
            this._drop();
        this._owner = owner;
    }

    _vanished() {
        this._drop();
        this._owner = null;
    }

    _authorize(invocation) {
        if (this._owner !== null && invocation.get_sender() === this._owner)
            return true;
        failure(invocation, Gio.DBusError.ACCESS_DENIED, `${invocation.get_method_name()} is only for Pith`);
        return false;
    }

    _drop() {
        for (const id of [...this._grabs.keys()])
            this._ungrab(id);
        this._released.clear();
        this._hide();
        this._removeButton();
    }

    _unfollow() {
        for (const id of this._geometry) {
            try {
                this._followed.disconnect(id);
            } catch {
                break;
            }
        }
        this._geometry = [];
        this._followed = null;
    }

    _follow() {
        this._unfollow();
        const window = global.display.focus_window;
        if (window) {
            this._followed = window;
            this._geometry = GEOMETRY_SIGNALS.map(name => window.connect(name, () => this._changed()));
        }
        this._changed();
    }

    _changed() {
        this._export.emit_signal(FOCUSED_CHANGED, new GLib.Variant('()', []));
    }

    _removeButton() {
        if (this._button)
            this._button.destroy();
        this._button = null;
    }

    _choose(index) {
        Gio.DBus.session.call(APP_NAME, APP_PATH, APP_INTERFACE, APP_ACTIVATE,
            new GLib.Variant('(i)', [index]), null, Gio.DBusCallFlags.NO_AUTO_START, -1, null, null);
    }

    _entry(label, kind, enabled, checked, index) {
        if (kind === MENU_SEPARATOR)
            return new PopupMenu.PopupSeparatorMenuItem();
        const check = kind === MENU_CHECK;
        const item = check ? new PopupMenu.PopupSwitchMenuItem(label, checked) : new PopupMenu.PopupMenuItem(label);
        item.setSensitive(enabled && kind !== MENU_INFO);
        if (kind === MENU_COMMAND || check)
            item.connect('activate', () => this._choose(index));
        return item;
    }

    _showMenu(items) {
        if (items.length === 0) {
            this._removeButton();
            return;
        }
        if (!this._button) {
            this._button = new PanelMenu.Button(0.5, PANEL_TITLE, false);
            this._button.add_child(new St.Label({text: PANEL_TITLE, y_align: Clutter.ActorAlign.CENTER}));
            Main.panel.addToStatusArea(PANEL_ROLE, this._button);
        }
        const menu = this._button.menu;
        menu.removeAll();
        items.forEach(([label, kind, enabled, checked], index) => {
            menu.addMenuItem(this._entry(label.slice(0, MAX_MENU_LABEL), kind, enabled, checked, index));
        });
    }

    _hide() {
        this._actor.hide();
        this._actor.set_content(null);
    }

    _ungrab(id) {
        const grab = this._grabs.get(id);
        if (!grab)
            return false;
        this._grabs.delete(id);
        this._released.add(grab.signature);
        return global.display.ungrab_accelerator(grab.action);
    }

    _activate(action) {
        for (const [id, grab] of this._grabs.entries()) {
            if (grab.action !== action)
                continue;
            Gio.DBus.session.call(APP_NAME, APP_PATH, APP_INTERFACE, APP_PRESS,
                new GLib.Variant('(i)', [id]), null, Gio.DBusCallFlags.NO_AUTO_START, -1, null, null);
            return;
        }
    }

    GrabAsync([accelerator, id], invocation) {
        if (!this._authorize(invocation))
            return;
        const chord = parseAccelerator(accelerator);
        if (!chord) {
            failure(invocation, Gio.DBusError.INVALID_ARGS, 'not a key Pith takes');
            return;
        }
        this._ungrab(id);
        if (this._grabs.size >= MAX_GRABS) {
            invocation.return_value(new GLib.Variant('(b)', [false]));
            return;
        }
        const action = global.display.grab_accelerator(accelerator, Meta.KeyBindingFlags.NONE);
        if (action === Meta.KeyBindingAction.NONE) {
            invocation.return_value(new GLib.Variant('(b)', [false]));
            return;
        }
        Main.wm.allowKeybinding(Meta.external_binding_name_for_action(action), Shell.ActionMode.NORMAL);
        const taken = signature(chord.key, chord.modifiers);
        this._grabs.set(id, {action, signature: taken});
        this._released.delete(taken);
        invocation.return_value(new GLib.Variant('(b)', [true]));
    }

    UngrabAsync([id], invocation) {
        if (!this._authorize(invocation))
            return;
        this._ungrab(id);
        invocation.return_value(null);
    }

    PressAsync([name, modifiers], invocation) {
        if (!this._authorize(invocation))
            return;
        const known = modifiers.every(modifier => [...MODIFIERS.values()].includes(modifier));
        const wanted = signature(name, modifiers);
        if (!known || !(wanted === TAB_SIGNATURE || this._released.delete(wanted))) {
            failure(invocation, Gio.DBusError.ACCESS_DENIED, 'not a key Pith took');
            return;
        }
        const key = Clutter[`KEY_${name}`];
        const held = modifiers.map(modifier => Clutter[`KEY_${modifier}`]);
        if (key === undefined || held.includes(undefined)) {
            failure(invocation, Gio.DBusError.INVALID_ARGS, 'not a key name');
            return;
        }
        const type = (keyval, state) => {
            this._keyboard.notify_keyval(GLib.get_monotonic_time(), keyval, state);
        };
        for (const modifier of held)
            type(modifier, Clutter.KeyState.PRESSED);
        type(key, Clutter.KeyState.PRESSED);
        type(key, Clutter.KeyState.RELEASED);
        for (const modifier of held.reverse())
            type(modifier, Clutter.KeyState.RELEASED);
        invocation.return_value(null);
    }

    ShowAsync([x, y, width, height, pixels], invocation) {
        if (!this._authorize(invocation))
            return;
        const valid = width > 0 && width <= MAX_WIDTH && height > 0 && height <= MAX_HEIGHT &&
            pixels.length === width * height * BYTES_PER_PIXEL;
        if (!valid) {
            this._hide();
            failure(invocation, Gio.DBusError.INVALID_ARGS, 'bad overlay size');
            return;
        }
        const content = St.ImageContent.new_with_preferred_size(width, height);
        const context = shellMajor() >= CONTEXT_BACKEND_FROM
            ? [backend().get_cogl_context()]
            : [];
        content.set_bytes(...context, GLib.Bytes.new(pixels), Cogl.PixelFormat.BGRA_8888_PRE,
            width, height, width * BYTES_PER_PIXEL);
        this._actor.set_content(content);
        this._actor.set_position(x, y);
        this._actor.set_size(width, height);
        this._actor.show();
        Main.layoutManager.uiGroup.set_child_above_sibling(this._actor, null);
        invocation.return_value(null);
    }

    HideAsync(_params, invocation) {
        if (!this._authorize(invocation))
            return;
        this._hide();
        invocation.return_value(null);
    }

    FocusedAsync(_params, invocation) {
        if (!this._authorize(invocation))
            return;
        const window = global.display.focus_window;
        const rect = window ? clientRect(window) : {x: 0, y: 0, width: 0, height: 0};
        invocation.return_value(new GLib.Variant('(iiii)', [rect.x, rect.y, rect.width, rect.height]));
    }

    VersionAsync(_params, invocation) {
        invocation.return_value(new GLib.Variant('(u)', [this._version]));
    }

    SetMenuAsync([items], invocation) {
        if (!this._authorize(invocation))
            return;
        const valid = items.length <= MAX_MENU_ITEMS && items.every(([label, kind]) =>
            typeof label === 'string' && kind >= MENU_COMMAND && kind <= MENU_CHECK);
        if (!valid) {
            failure(invocation, Gio.DBusError.INVALID_ARGS, 'bad menu');
            return;
        }
        this._showMenu(items);
        invocation.return_value(null);
    }
}

export default class PithExtension extends Extension {
    enable() {
        this._service = new Service(Number(this.metadata.version));
    }

    disable() {
        this._service.destroy();
        this._service = null;
    }
}
