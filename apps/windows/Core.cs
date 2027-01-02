using System.Text.Json;
using System.Text.Json.Nodes;

namespace Screens;

/// A reply from the core that says `"ok": false`, as
/// [Core.reply](docs/ffi.md) describes: its `error` message, or the messages
/// of its `rejected` list.
sealed class CoreException : Exception {
    public CoreException(string message) : base(message) { }
}

/// The C# side of the Rust core: every request is a JSON command, the same
/// commands that back the Mac app, the CLI and the MCP server, so the app and
/// agents edit the same way. Mirrors `Core.swift`.
sealed class Core : IDisposable {
    /// The core's handle. It is for one thread at a time, so [call](Call) and
    /// [take](Take) hold `gate` while they use it. Zero once disposed.
    IntPtr handle;
    readonly object gate = new();

    Core(IntPtr handle, string root) {
        this.handle = handle;
        Root = root;
    }

    /// The project folder this core was opened on.
    public string Root { get; }

    /// Opens a project. Its files are read here, on whichever thread this runs,
    /// as that can take long, such as when they have to be downloaded first.
    public static Core Open(string root) {
        IntPtr handle = Native.screens_open(root, out IntPtr error);
        if (handle == IntPtr.Zero) {
            throw new CoreException(Native.TakeString(error) is { } message && message.Length > 0
                ? message
                : "Could not open project");
        }
        return new Core(handle, root);
    }

    /// Runs a JSON command that needs the session and returns its reply.
    public JsonNode Call(string request) {
        lock (gate) {
            if (handle == IntPtr.Zero) throw new ObjectDisposedException(nameof(Core));
            return Reply(Native.screens_call(handle, request));
        }
    }

    /// Runs a JSON command that can take long on the project folder — one that
    /// uses the network, waits on the disk, or sets the project up — on whichever
    /// thread this runs, leaving the session free meanwhile.
    public static JsonNode RemoteCall(string root, string request) {
        return Reply(Native.screens_remote_call(root, request));
    }

    /// Gives the session what [Read](Read) read, and frees that. Returns null
    /// when `reading` is zero, having only freed it.
    public JsonNode? Take(IntPtr reading) {
        lock (gate) {
            if (handle == IntPtr.Zero) {
                // Only frees, the way the C interface says a NULL handle does.
                Native.screens_take(IntPtr.Zero, reading);
                return null;
            }
            return Reply(Native.screens_take(handle, reading));
        }
    }

    /// Reads the project folder again, with its fonts or without, after
    /// `reload_if_changed` said that some are `pending`. Runs on whichever
    /// thread this is called from; hand the reading to [Take](Take).
    public static IntPtr Read(string root, bool fonts) => Native.screens_read(root, fonts);

    /// Draws a screen into `pixels`, the `width` x `height` BGRA8888 pixels of
    /// a buffer pinned for the P/Invoke call, and says what the core
    /// painted: whether it drew, its motion value, and the time from which the
    /// canvas looks different when something in view moves. Like
    /// [Call](Call), it holds the gate: the handle is for one thread at a time.
    public (bool drew, int motion, double next) Render(
        string? screen,
        string? breakpoint,
        string? state,
        byte[] pixels,
        int width,
        int height,
        ViewTransform view,
        uint pasteboard,
        double time, string? modes = null, string? locale = null) {
        lock (gate) {
            if (handle == IntPtr.Zero) throw new ObjectDisposedException(nameof(Core));
            if (width <= 0 || height <= 0 || pixels.Length != checked(width * height * 4))
                throw new ArgumentException("Invalid canvas dimensions.");
            bool drew = Native.screens_render_cpu(
                handle, screen, breakpoint, state, modes, locale,
                pixels, width, height, view, pasteboard, time,
                out int motion, out double next);
            return (drew, motion, next);
        }
    }

    // Only the recording and handoff need the session. The expensive device
    // setup and shader compilation can run while the UI still draws on CPU.
    public bool PrepareGpu(string screen, string? breakpoint, string? state,
        int width, int height, ViewTransform view) {
        IntPtr recording;
        lock (gate) {
            if (handle == IntPtr.Zero) return false;
            recording = Native.screens_d3d_record(handle, screen, breakpoint, state, width, height, view);
        }
        var renderer = Native.screens_d3d_prepare(recording);
        // A null handle releases the prepared renderer after a close or switch.
        lock (gate) return Native.screens_d3d_take(handle, renderer);
    }

    // Attach the borrowed swap chain while the handle is still locked.
    public (bool drew, int motion, double next) RenderGpu(
        string screen, string? breakpoint, string? state, int width, int height,
        ViewTransform view, double time, Action<IntPtr> attach, string? modes = null, string? locale = null, uint pasteboard = 0) {
        lock (gate) {
            if (handle == IntPtr.Zero) throw new ObjectDisposedException(nameof(Core));
            var chain = Native.screens_render_d3d(handle, screen, breakpoint, state, modes, locale,
                width, height, view, pasteboard, time, out int motion, out double next);
            if (chain == IntPtr.Zero) return (false, 0, 0);
            attach(chain);
            return (true, motion, next);
        }
    }

    public void Dispose() {
        lock (gate) {
            if (handle != IntPtr.Zero) {
                Native.screens_close(handle);
                handle = IntPtr.Zero;
            }
        }
    }

    /// Takes a reply from the core, throwing its error when it has one, the way
    /// `Core.reply` does on the Mac.
    static JsonNode Reply(IntPtr reply) {
        if (reply == IntPtr.Zero) throw new CoreException("No reply");
        string text = Native.TakeString(reply);
        JsonNode node;
        try {
            node = JsonNode.Parse(text) ?? throw new CoreException("Empty reply");
        } catch (JsonException e) {
            throw new CoreException($"Bad reply: {e.Message}");
        }
        if (node is JsonObject obj && obj["ok"]?.GetValue<bool>() == false) {
            throw new CoreException(Describe(obj));
        }
        return node;
    }

    /// The core's way of saying no: an `error` message, or the messages of a
    /// `rejected` list, each maybe with the modes that caused it.
    static string Describe(JsonObject reply) {
        if (reply["rejected"] is JsonArray rejected) {
            var messages = rejected
                .Select(r => r?["message"]?.GetValue<string>() ?? "rejected")
                .ToArray();
            if (messages.Length > 0) return string.Join("; ", messages);
        }
        return reply["error"]?.GetValue<string>() ?? "Unknown error";
    }
}
