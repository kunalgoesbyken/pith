const activated = workspace.windowActivated || workspace.clientActivated;
let followed = null;

function active() {
    return workspace.activeWindow || workspace.activeClient;
}

function publish() {
    const window = active();
    let frame = "";
    if (window) {
        const area = window.clientGeometry;
        frame = [area.x, area.y, area.width, area.height].map(Math.round).join(",");
    }
    callDBus("__SERVICE__", "__PATH__", "__INTERFACE__", "__METHOD__", frame);
}

function follow(window) {
    if (followed && followed.frameGeometryChanged) {
        followed.frameGeometryChanged.disconnect(publish);
    }
    followed = window;
    if (window && window.frameGeometryChanged) {
        window.frameGeometryChanged.connect(publish);
    }
    publish();
}

activated.connect(follow);
follow(active());
