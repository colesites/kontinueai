# Prints the active window's accessibility tree (AT-SPI) as JSON and, when asked
# to, takes the screenshot through the desktop portal, the only way Wayland
# offers on GNOME. Used by snapshot.rs. Needs python3-gi, which most desktops have.
import json, os, shutil, sys, time

out = {"app": "", "windows": []}
deadline = time.monotonic() + 6


def tree():
    import gi

    gi.require_version("Atspi", "2.0")
    from gi.repository import Atspi

    count = 0

    def walk(item, depth):
        nonlocal count
        if item is None or count >= 400 or depth > 14 or time.monotonic() > deadline:
            return None
        count += 1
        role = item.get_role_name() or ""
        node = {"role": role, "name": item.get_name() or "", "description": item.get_description() or ""}
        # What is typed in a password box stays there.
        if role != "password text":
            try:
                text = item.get_text_iface()
                if text:
                    node["value"] = Atspi.Text.get_text(text, 0, 200)
            except Exception:
                pass
        children = []
        for index in range(min(item.get_child_count(), 200)):
            try:
                child = walk(item.get_child_at_index(index), depth + 1)
            except Exception:
                continue
            if child:
                children.append(child)
        if children:
            node["children"] = children
        return node

    desktop = Atspi.get_desktop(0)
    for app_index in range(desktop.get_child_count()):
        app = desktop.get_child_at_index(app_index)
        if app is None:
            continue
        for index in range(app.get_child_count()):
            window = app.get_child_at_index(index)
            if window and window.get_state_set().contains(Atspi.StateType.ACTIVE):
                out["app"] = app.get_name() or ""
                out["windows"] = [walk(window, 0)]
                return


def portal(path):
    from gi.repository import Gio, GLib

    bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)
    loop = GLib.MainLoop()
    token = "kontinue%d" % os.getpid()
    sender = bus.get_unique_name()[1:].replace(".", "_")
    result = {}

    def answered(_bus, _sender, _path, _interface, _signal, values):
        code, details = values.unpack()
        result["uri"] = details.get("uri") if code == 0 else None
        loop.quit()

    bus.signal_subscribe(
        "org.freedesktop.portal.Desktop",
        "org.freedesktop.portal.Request",
        "Response",
        "/org/freedesktop/portal/desktop/request/%s/%s" % (sender, token),
        None,
        Gio.DBusSignalFlags.NONE,
        answered,
    )
    options = {"handle_token": GLib.Variant("s", token), "interactive": GLib.Variant("b", False)}
    bus.call_sync(
        "org.freedesktop.portal.Desktop",
        "/org/freedesktop/portal/desktop",
        "org.freedesktop.portal.Screenshot",
        "Screenshot",
        GLib.Variant("(sa{sv})", ("", options)),
        None,
        Gio.DBusCallFlags.NONE,
        5000,
        None,
    )
    # The first time, the desktop asks whether Kontinue may do this.
    GLib.timeout_add_seconds(25, loop.quit)
    loop.run()
    if result.get("uri"):
        # The portal made this file for us in the person's Pictures folder.
        shutil.move(GLib.filename_from_uri(result["uri"])[0], path)


try:
    tree()
except Exception as error:
    out["error"] = str(error)
if len(sys.argv) > 1:
    try:
        portal(sys.argv[1])
    except Exception as error:
        out["imageError"] = str(error)
print(json.dumps(out))
