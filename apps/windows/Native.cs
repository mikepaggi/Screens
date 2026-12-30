using System.Runtime.InteropServices;

namespace Screens;

/// The canvas view transform, as the core's `ScreensViewTransform`: view point
/// = document point * Zoom + offset, drawn at `PixelScale` the window's backing
/// scale.
[StructLayout(LayoutKind.Sequential)]
public struct ViewTransform {
    public double OffsetX;
    public double OffsetY;
    public double Zoom;
    public double PixelScale;

    // WinUI input and automation bounds are in DIPs. Only the renderer
    // multiplies by PixelScale when allocating and drawing physical pixels.
    public readonly (double X, double Y) Document(double x, double y) =>
        ((x - OffsetX) / Zoom, (y - OffsetY) / Zoom);

    public readonly (double X, double Y) CanvasPoint(double x, double y) =>
        (OffsetX + x * Zoom, OffsetY + y * Zoom);

    // Leave room for the focus ring and resize handle. For oversized layers
    // keep the visible portion stable, or show the leading edge if fully hidden.
    public static double Reveal(double start, double size, double viewport) {
        double inset = Math.Min(8, viewport / 2);
        if (size > viewport - 2 * inset)
            return start < viewport && start + size > 0 ? 0 : inset - start;
        return Math.Clamp(start, inset, Math.Max(inset, viewport - inset - size)) - start;
    }
}

/// The C interface of the Rust core, as declared in
/// crates/screens-ffi/include/screens.h. Strings in and out are UTF-8 and
/// NUL-terminated; every string the core returns is freed with
/// [screens_string_free](Native.screens_string_free). The handle from
/// [screens_open](Native.screens_open) is for one thread at a time; [Core](Core)
/// serializes calls to it.
static class Native {
    public const string Library = "screens_ffi";

    /// Opens a project folder. It may run on any thread, as reading the files
    /// can take long. NULL on failure; `error` then holds a message to free.
    [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
    public static extern IntPtr screens_open(
        [MarshalAs(UnmanagedType.LPUTF8Str)] string path,
        out IntPtr error);

    /// Releases the handle from [screens_open](Native.screens_open).
    [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
    public static extern void screens_close(IntPtr handle);

    /// Runs one JSON command and returns the JSON reply, to free with
    /// [screens_string_free](Native.screens_string_free).
    [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
    public static extern IntPtr screens_call(
        IntPtr handle,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string request);

    /// Runs a JSON command that can take long on the project folder at `path`,
    /// with no handle, so it may run on any thread while one is in use. Free
    /// the reply.
    [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
    public static extern IntPtr screens_remote_call(
        [MarshalAs(UnmanagedType.LPUTF8Str)] string path,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string request);

    /// Reads the project folder at `path` again, with its fonts or without, for
    /// [screens_take](Native.screens_take). Free the reading with
    /// [screens_take](Native.screens_take), which also hands it to the session.
    [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
    public static extern IntPtr screens_read(
        [MarshalAs(UnmanagedType.LPUTF8Str)] string path,
        [MarshalAs(UnmanagedType.I1)] bool fonts);

    /// Gives the session what [screens_read](Native.screens_read) read, and
    /// frees that. Replies like `reload_if_changed`. With IntPtr.Zero for
    /// `handle` it only frees. Free the reply.
    [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
    public static extern IntPtr screens_take(IntPtr handle, IntPtr reading);

    /// Draws a screen into `pixels`, the `width` x `height` tightly packed
    /// BGRA8888 premultiplied pixels the pointer says, which the caller owns and
    /// keeps alive; a null `screen` draws the base design of every screen. The
    /// same arguments and motion answers as `screens_render_metal`, for a shell
    /// that blits its own pixels. `motion` receives one of the core's MOTION_
    /// values; with 3 (in view), `next` is the time from which the canvas looks
    /// different. Returns false when it could not draw.
    [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
    [return: MarshalAs(UnmanagedType.I1)]
    public static extern bool screens_render_cpu(
        IntPtr handle,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string? screen,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string? breakpoint,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string? state,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string? modes,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string? locale,
        [Out] byte[] pixels,
        int width,
        int height,
        ViewTransform view,
        uint pasteboard,
        double time,
        out int motion,
        out double next);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
    [return: MarshalAs(UnmanagedType.I1)]
    public static extern bool screens_has_d3d();

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
    public static extern IntPtr screens_d3d_record(IntPtr handle,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string screen,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string? breakpoint,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string? state,
        int width, int height, ViewTransform view);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
    public static extern IntPtr screens_d3d_prepare(IntPtr recording);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
    [return: MarshalAs(UnmanagedType.I1)]
    public static extern bool screens_d3d_take(IntPtr handle, IntPtr renderer);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
    public static extern IntPtr screens_render_d3d(
        IntPtr handle,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string? screen,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string? breakpoint,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string? state,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string? modes,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string? locale,
        int width, int height, ViewTransform view, uint pasteboard, double time,
        out int motion, out double next);

    /// Frees a string the core made.
    [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
    public static extern void screens_string_free(IntPtr s);

    /// Copies a NUL-terminated UTF-8 string the core made and frees it, the
    /// way `String(cString:)` does on the Mac.
    public static string TakeString(IntPtr s) {
        if (s == IntPtr.Zero) return "";
        try {
            return Marshal.PtrToStringUTF8(s) ?? "";
        } finally {
            screens_string_free(s);
        }
    }
}
