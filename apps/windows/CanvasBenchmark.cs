#if CANVAS_BENCHMARK
using System.Diagnostics;
using System.IO;
using System.Text.Json;
using Microsoft.UI.Xaml.Media;

namespace Screens;

// Built only by tests/benchmark.ps1. Use the real WinUI drawing and presentation
// paths. Composition callbacks measure redraw cadence, not scanout times.
public partial class MainWindow {
    bool measuring, rejectAttachment;
    double handoffDrawMs;
    long gpuReady;

    void BenchmarkFrame(long started, int width, int height) {
        if (measuring) {
            if (gpuReady == 0 && attachedChain != IntPtr.Zero) {
                gpuReady = Stopwatch.GetTimestamp();
                handoffDrawMs = Stopwatch.GetElapsedTime(started, gpuReady).TotalMilliseconds;
            }
            return;
        }
        if (Environment.GetEnvironmentVariable("SCREENS_BENCH_RESULT") is not string output) return;
        measuring = true;
        long first = Stopwatch.GetTimestamp();
        double firstDrawMs = Stopwatch.GetElapsedTime(started, first).TotalMilliseconds;
        var process = Process.GetCurrentProcess();
        double startupMs = (DateTime.UtcNow - process.StartTime.ToUniversalTime()).TotalMilliseconds;
        string screen = design!["id"]!.ToString();
        if (attachedChain != IntPtr.Zero) throw new InvalidOperationException("Expected a CPU first frame.");
        string renderer = gpu == GpuState.Disabled ? "cpu" : "d3d";
        double maxTransitionGapMs = 0, maxPendingDrawMs = 0;
        int pendingRedraws = 0;
        const int warmup = 24, samples = 120;
        double[] drawMs = new double[samples], intervalMs = new double[samples];
        int frame = -warmup;
        long last = 0;
        TimeSpan cpuStart = default;
        double origin = view.OffsetX;
        CompositionTarget.Rendering += Tick;

        void Tick(object? sender, object args) {
            if (closed) {
                CompositionTarget.Rendering -= Tick;
                return;
            }
            if (frame == 0) cpuStart = process.TotalProcessorTime;
            // Move the cached drawing a few points, so each redraw changes pixels.
            int step = renderer == "d3d" && gpuReady == 0 ? pendingRedraws : frame;
            view.OffsetX = origin + 4 * Math.Sin(step * 0.1);
            long start = Stopwatch.GetTimestamp();
            var result = DrawFrame(core!, screen, width, height, frame / 120.0, view);
            double elapsed = Stopwatch.GetElapsedTime(start).TotalMilliseconds;
            if (!result.drew || (renderer == "d3d" && gpu == GpuState.Disabled) ||
                Math.Round(CanvasArea.ActualWidth * view.PixelScale) != width ||
                Math.Round(CanvasArea.ActualHeight * view.PixelScale) != height)
                throw new InvalidOperationException("Renderer or canvas changed during measurement.");
            if (renderer == "d3d" && frame == -warmup) {
                if (last != 0) maxTransitionGapMs = Math.Max(maxTransitionGapMs,
                    Stopwatch.GetElapsedTime(last, start).TotalMilliseconds);
                if (gpuReady == 0) {
                    maxPendingDrawMs = Math.Max(maxPendingDrawMs, elapsed);
                    pendingRedraws++;
                    last = start;
                    return;
                }
                if (canvasBitmap != null || attachedChain == IntPtr.Zero)
                    throw new InvalidOperationException("GPU handoff failed.");
            }
            if (frame >= 0) {
                drawMs[frame] = elapsed;
                intervalMs[frame] = Stopwatch.GetElapsedTime(last, start).TotalMilliseconds;
            }
            last = start;
            if (++frame != samples) return;
            CompositionTarget.Rendering -= Tick;
            double cpuMsPerFrame = (process.TotalProcessorTime - cpuStart).TotalMilliseconds / samples;
            process.Dispose();
            if (renderer == "d3d") {
                // Outside the timed sample, emulate a panel refusing a new chain.
                AttachChain(IntPtr.Zero);
                rejectAttachment = true;
                for (int i = 0; i < 2; i++) {
                    var recovered = DrawFrame(core!, screen, width, height, -1, view);
                    if (!recovered.drew || gpu != GpuState.Disabled || attachedChain != IntPtr.Zero || canvasBitmap == null)
                        throw new InvalidOperationException("CPU fallback failed.");
                }
            }
            File.WriteAllText(output, JsonSerializer.Serialize(new {
                screen, renderer, width, height, startupMs, firstDrawMs, cpuMsPerFrame, drawMs, intervalMs,
                gpuReadyMs = gpuReady == 0 ? 0 : Stopwatch.GetElapsedTime(first, gpuReady).TotalMilliseconds,
                handoffDrawMs, maxTransitionGapMs, maxPendingDrawMs, pendingRedraws
            }));
            DispatcherQueue.TryEnqueue(Close);
        }
    }
}
#endif
