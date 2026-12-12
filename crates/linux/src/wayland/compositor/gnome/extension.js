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

const BUS_NAME = 'org.pith.Shell';
const OBJECT_PATH = '/org/pith/Shell';
const APP_NAME = 'org.pith.Pith';
const APP_PATH = '/org/pith/Pith';
const APP_INTERFACE = 'org.pith.Pith';
const APP_PRESS = 'Press';
const MAX_GRABS = 16;
const MAX_WIDTH = 4096;
const MAX_HEIGHT = 1024;
const BYTES_PER_PIXEL = 4;
const CONTEXT_BACKEND_FROM = 48;
const CLIENT_CONTENT_RECT_FROM = 47;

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
  </interface>
</node>`;

const shellMajor = () => Number.parseInt(PACKAGE_VERSION.split('.')[0], 10);

const backend = () => shellMajor() >= CONTEXT_BACKEND_FROM
    ? global.stage.context.get_backend()
    : Clutter.get_default_backend();

const failure = (invocation, code, message) => {
    invocation.return_error_literal(Gio.DBusError, code, message);
};

class Service {
    constructor() {
        this._grabs = new Map();
        this._owners = new Map();
        this._shownBy = null;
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
    }

    destroy() {
        Gio.bus_unown_name(this._name);
        this._export.unexport();
        Main.overview.disconnect(this._overview);
        global.display.disconnect(this._activated);
        for (const owner of [...this._owners.keys()])
            this._release(owner);
        this._actor.destroy();
        this._keyboard = null;
    }

    _hide() {
        this._actor.hide();
        this._actor.set_content(null);
        this._shownBy = null;
    }

    _watch(owner) {
        if (this._owners.has(owner))
            return;
        const watch = Gio.bus_watch_name(Gio.BusType.SESSION, owner, Gio.BusNameWatcherFlags.NONE,
            null, () => this._release(owner));
        this._owners.set(owner, watch);
    }

    _release(owner) {
        for (const [id, grab] of [...this._grabs.entries()]) {
            if (grab.owner === owner)
                this._ungrab(id);
        }
        if (this._shownBy === owner)
            this._hide();
        const watch = this._owners.get(owner);
        if (watch !== undefined)
            Gio.bus_unwatch_name(watch);
        this._owners.delete(owner);
    }

    _ungrab(id) {
        const grab = this._grabs.get(id);
        if (!grab)
            return false;
        this._grabs.delete(id);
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
        this._ungrab(id);
        const owner = invocation.get_sender();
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
        this._grabs.set(id, {action, owner});
        this._watch(owner);
        invocation.return_value(new GLib.Variant('(b)', [true]));
    }

    UngrabAsync([id], invocation) {
        this._ungrab(id);
        invocation.return_value(null);
    }

    PressAsync([name, modifiers], invocation) {
        const key = Clutter.keyval_from_name(name);
        const held = modifiers.map(modifier => Clutter.keyval_from_name(modifier));
        if (!key || held.some(modifier => !modifier)) {
            failure(invocation, Gio.DBusError.INVALID_ARGS, 'unknown key');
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
        this._shownBy = invocation.get_sender();
        this._watch(this._shownBy);
        invocation.return_value(null);
    }

    HideAsync(_params, invocation) {
        this._hide();
        invocation.return_value(null);
    }

    FocusedAsync(_params, invocation) {
        const window = global.display.focus_window;
        let rect = {x: 0, y: 0, width: 0, height: 0};
        if (window) {
            rect = shellMajor() >= CLIENT_CONTENT_RECT_FROM
                ? window.get_client_content_rect()
                : this._legacyClientRect(window);
        }
        invocation.return_value(new GLib.Variant('(iiii)', [rect.x, rect.y, rect.width, rect.height]));
    }

    _legacyClientRect(window) {
        const frame = window.get_frame_rect();
        return window.is_client_decorated() ? frame : window.frame_rect_to_client_rect(frame);
    }
}

export default class PithExtension extends Extension {
    enable() {
        this._service = new Service();
    }

    disable() {
        this._service.destroy();
        this._service = null;
    }
}
