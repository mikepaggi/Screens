// C interface to the Screens core. Requests and replies are JSON strings;
// see crates/screens-ffi/src/commands.rs for the command set.
#ifndef SCREENS_H
#define SCREENS_H

#include <stdbool.h>
#include <stdint.h>

typedef struct ScreensHandle ScreensHandle;
typedef struct ScreensReading ScreensReading;

typedef struct {
    double offset_x;    // view points
    double offset_y;
    double zoom;        // 1.0 = 100%
    double pixel_scale; // backing scale factor, 2.0 on Retina
} ScreensViewTransform;

// Opens a project folder. It may run on any thread, as reading the files can
// take long; the handle is then for one thread at a time. NULL on failure;
// *error then holds a message.
ScreensHandle *screens_open(const char *path, char **error);
void screens_close(ScreensHandle *handle);

// Runs a JSON command, e.g. {"cmd":"screen","screen":"home"}. Free the reply.
char *screens_call(ScreensHandle *handle, const char *request_json);
void screens_string_free(char *s);

// Runs a command that can take long on the project folder at path: one that
// uses the network ("git_push", "git_fetch" or a "pr_" one), or another "git_"
// one that docs/ffi.md lists, or a "setup_" one, which makes a new project for
// the app in the folder at path. Before one that changes files or commits them,
// send "hold_files" to an open handle. Takes no handle itself, so it may
// run on any thread while one is in use. Free the reply.
char *screens_remote_call(const char *path, const char *request_json);

// Reads a project folder again, with its fonts or without, after
// "reload_if_changed" with "later" said "pending". Takes no handle, so it may
// run on any thread while one is in use.
ScreensReading *screens_read(const char *path, bool fonts);
// Gives the project what was read, and frees that. Replies like
// "reload_if_changed"; free the reply. With a NULL handle it only frees.
char *screens_take(ScreensHandle *handle, ScreensReading *reading);

// Draws a screen into a BGRA8 Metal texture, at a breakpoint unless
// breakpoint is NULL, and in one of its designed states unless state is NULL.
// "*" draws every layout side by side, placed as the "board" command reports,
// and "**" each platform's screen of the same view, placed as "board" with
// "platforms" reports. A NULL screen_id draws the base design of every
// screen, placed as the "all_screens" command reports. modes previews token modes, as JSON such as
// {"color-mode":"dark"}, or is NULL. locale shows another language, such as
// "de", or is NULL. Pointers are id<MTLDevice>, id<MTLCommandQueue> and
// id<MTLTexture>. pasteboard is 0xRRGGBBAA. Images that move are drawn as they
// are time seconds after they started; when it is negative, as the frame they
// show where nothing moves. motion, unless NULL, is set to one of these. With
// SCREENS_MOTION_IN_VIEW, next, unless NULL, is set to the time from which the
// canvas looks different.
#define SCREENS_MOTION_NONE 0        // no image can move
#define SCREENS_MOTION_STOPPED 1     // some can, but none does
#define SCREENS_MOTION_OUT_OF_VIEW 2 // some move, but not in view
#define SCREENS_MOTION_IN_VIEW 3     // draw again at next
bool screens_render_metal(ScreensHandle *handle, const char *screen_id,
                          const char *breakpoint, const char *state,
                          const char *modes, const char *locale,
                          void *device, void *queue, void *texture,
                          int32_t width, int32_t height,
                          ScreensViewTransform view, uint32_t pasteboard,
                          double time, int32_t *motion, double *next);

// Draws a screen, at a breakpoint unless breakpoint is NULL, and in one of its
// designed states unless state is NULL, into `pixels`, a tightly packed
// BGRA8888 premultiplied buffer the caller owns; a NULL screen_id draws the
// base design of every screen. The same arguments and motion answers as
// screens_render_metal, for a shell that blits its own pixels — the Windows
// app does. `pixels` must be writable for width x height pixels, four bytes
// each, and width and height must be positive. The buffer is drawn as sRGB, so
// colors outside sRGB are gamut-mapped the way browsers do.
bool screens_render_cpu(ScreensHandle *handle, const char *screen_id,
                       const char *breakpoint, const char *state,
                       const char *modes, const char *locale,
                       uint8_t *pixels, int32_t width, int32_t height,
                       ScreensViewTransform view, uint32_t pasteboard,
                       double time, int32_t *motion, double *next);

#ifdef _WIN32
bool screens_has_d3d(void);
// Record under the session lock, prepare on a worker without the lock,
// then take under the lock. Each call consumes the previous result, including
// NULL. Pass a NULL handle to take to discard after a project closes.
typedef struct ScreensD3dWarmup ScreensD3dWarmup;
typedef struct ScreensD3dRenderer ScreensD3dRenderer;
ScreensD3dWarmup *screens_d3d_record(ScreensHandle *handle, const char *screen_id,
                                    const char *breakpoint, const char *state,
                                    int32_t width, int32_t height, ScreensViewTransform view);
ScreensD3dRenderer *screens_d3d_prepare(ScreensD3dWarmup *recording);
bool screens_d3d_take(ScreensHandle *handle, ScreensD3dRenderer *renderer);
// Only exported with d3d. Same selection and timing as screens_render_cpu.
// Call on the UI thread. Returns a borrowed IDXGISwapChain3 until the next
// D3D call or handle close, or NULL to fall back to screens_render_cpu.
void *screens_render_d3d(ScreensHandle *handle, const char *screen_id,
                         const char *breakpoint, const char *state,
                         const char *modes, const char *locale,
                         int32_t width, int32_t height,
                         ScreensViewTransform view, uint32_t pasteboard,
                         double time, int32_t *motion, double *next);
#endif

#endif
