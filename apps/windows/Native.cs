using System.Runtime.InteropServices;

namespace Screens;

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
        [MarshalAs(UnmanagedType.Bool)] bool fonts);

    /// Gives the session what [screens_read](Native.screens_read) read, and
    /// frees that. Replies like `reload_if_changed`. With IntPtr.Zero for
    /// `handle` it only frees. Free the reply.
    [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
    public static extern IntPtr screens_take(IntPtr handle, IntPtr reading);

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
