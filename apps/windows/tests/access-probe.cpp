// The managed UIAutomationClient in PowerShell lacks LiveRegionChanged.
// Keep callbacks off PowerShell's thread. Listen only under the supplied window.
#include <windows.h>
#include <UIAutomation.h>
#include <winrt/Windows.Foundation.h>
#include <winrt/Windows.Graphics.Imaging.h>
#include <winrt/Windows.Media.Ocr.h>
#include <winrt/Windows.Security.Cryptography.h>
#include <winrt/Windows.Globalization.h>
#include <winrt/Windows.UI.ViewManagement.h>
#include <atomic>
#include <iostream>
#include <string>

using namespace winrt;
using namespace Windows::Graphics::Imaging;
using Windows::Media::Ocr::OcrEngine;

struct Listener : implements<Listener, IUIAutomationEventHandler> {
    std::atomic<int> events = 0;
    HRESULT __stdcall HandleAutomationEvent(IUIAutomationElement* sender, EVENTID) noexcept override {
        BSTR id = nullptr;
        if (SUCCEEDED(sender->get_CachedAutomationId(&id)) && id && !wcscmp(id, L"Status"))
            ++events;
        SysFreeString(id);
        return S_OK;
    }
};

void listen(HWND window) {
    auto automation = create_instance<IUIAutomation>(__uuidof(CUIAutomation));
    com_ptr<IUIAutomationElement> root;
    check_hresult(automation->ElementFromHandle(window, root.put()));
    com_ptr<IUIAutomationCacheRequest> cache;
    check_hresult(automation->CreateCacheRequest(cache.put()));
    check_hresult(cache->AddProperty(UIA_AutomationIdPropertyId));
    auto listener = make_self<Listener>();
    check_hresult(automation->AddAutomationEventHandler(UIA_LiveRegionChangedEventId,
        root.get(), TreeScope_Subtree, cache.get(), listener.get()));
    std::cout << "ready" << std::endl;
    std::string request;
    while (std::getline(std::cin, request))
        std::cout << listener->events.exchange(0) << std::endl;
    check_hresult(automation->RemoveAutomationEventHandler(UIA_LiveRegionChangedEventId,
        root.get(), listener.get()));
}

// No desktop DC, clipboard, image file or transcript output. Only the foreground
// recap belonging to the Windows Narrator executable can supply real pixels.
HWND recap() {
    HWND window = GetForegroundWindow();
    wchar_t name[128], path[MAX_PATH], system[MAX_PATH];
    DWORD pid, size = MAX_PATH;
    if (!window || !GetClassNameW(window, name, 128) || wcscmp(name, L"NarratorSpeechRecapDialog") ||
        !GetWindowThreadProcessId(window, &pid) || !GetSystemDirectoryW(system, MAX_PATH)) return nullptr;
    auto process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid);
    if (!process) return nullptr;
    auto ok = QueryFullProcessImageNameW(process, 0, path, &size);
    CloseHandle(process);
    return ok && !_wcsicmp(path, (std::wstring(system) + L"\\Narrator.exe").c_str()) ? window : nullptr;
}

void recognize(bool synthetic, std::wstring phrase) {
    HWND window = nullptr;
    RECT rect{0, 0, 960, 120};
    if (!synthetic) {
        window = recap();
        if (!window || !GetClientRect(window, &rect)) return;
    }
    int w = rect.right, h = rect.bottom;
    int limit = OcrEngine::MaxImageDimension();
    if (w <= 0 || h <= 0 || w > limit || h > limit) return;
    BITMAPINFO info{};
    info.bmiHeader = {sizeof(BITMAPINFOHEADER), w, -h, 1, 32, BI_RGB};
    void* data = nullptr;
    HDC dc = CreateCompatibleDC(nullptr);
    auto bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &data, nullptr, 0);
    if (!dc || !bitmap || !SelectObject(dc, bitmap)) return;
    if (synthetic) {
        FillRect(dc, &rect, (HBRUSH)GetStockObject(WHITE_BRUSH));
        auto font = CreateFontW(40,0,0,0,FW_NORMAL,0,0,0,DEFAULT_CHARSET,0,0,0,0,L"Segoe UI");
        SelectObject(dc, font);
        DrawTextW(dc, L"Amber maple garden    Create account", -1, &rect, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
    } else if (recap() != window || !PrintWindow(window, dc, PW_CLIENTONLY | 2) || recap() != window) {
        return;
    }
    GdiFlush();
    auto buffer = Windows::Security::Cryptography::CryptographicBuffer::CreateFromByteArray(
        array_view<const uint8_t>(static_cast<uint8_t*>(data), static_cast<uint8_t*>(data) + 4*w*h));
    DeleteDC(dc);
    DeleteObject(bitmap);
    auto pixels = SoftwareBitmap::CreateCopyFromBuffer(buffer, BitmapPixelFormat::Bgra8, w, h, BitmapAlphaMode::Ignore);
    auto engine = OcrEngine::TryCreateFromLanguage(Windows::Globalization::Language(L"en-US"));
    if (!engine) return;
    auto result = engine.RecognizeAsync(pixels).get();
    std::wstring words = L" ";
    for (auto c : result.Text()) {
        if (iswalnum(c)) words += wchar_t(towlower(c));
        else if (words.back() != L' ') words += L' ';
    }
    words += L" ";
    for (auto term : {phrase, std::wstring(L"create account"), std::wstring(L"violet satellite compass")}) {
        auto needle = L" " + term + L" ";
        auto first = words.find(needle);
        std::cout << (first == words.npos ? 0 : words.find(needle, first + 1) == words.npos ? 1 : 2);
    }
    std::cout << std::endl;
}

// A separate desktop within this logon session. Never switch to it or change
// the input desktop. Let the child inherit the test console for progress.
int isolated(int argc, wchar_t** argv) {
    std::wstring name = L"ScreensUI-" + std::to_wstring(GetCurrentProcessId());
    std::wstring command;
    for (int i = 2; i < argc; ++i) {
        std::wstring arg(argv[i]);
        if (arg.find(L'"') != arg.npos || arg.ends_with(L'\\')) return 2;
        command += L"\"" + arg + L"\" ";
    }
    auto desktop = CreateDesktopW(name.c_str(), nullptr, nullptr, 0, GENERIC_ALL, nullptr);
    check_pointer(desktop);
    STARTUPINFOW start{};
    start.cb = sizeof(start);
    start.lpDesktop = name.data();
    PROCESS_INFORMATION child{};
    DWORD result = 2;
    if (CreateProcessW(argv[2], command.data(), nullptr, nullptr, FALSE, 0,
                       nullptr, nullptr, &start, &child)) {
        CloseHandle(child.hThread);
        WaitForSingleObject(child.hProcess, INFINITE);
        GetExitCodeProcess(child.hProcess, &result);
        CloseHandle(child.hProcess);
    }
    CloseDesktop(desktop);
    return result;
}

int wmain(int argc, wchar_t** argv) try {
    if (argc > 3 && !wcscmp(argv[1], L"isolated")) return isolated(argc, argv);
    init_apartment();
    if (argc == 2 && !wcscmp(argv[1], L"settings")) {
        using namespace Windows::UI::ViewManagement;
        UISettings settings;
        std::cout << std::boolalpha
            << R"({"textPercent":)" << settings.TextScaleFactor() * 100
            << R"(,"animations":)" << settings.AnimationsEnabled()
            << R"(,"contrast":)" << AccessibilitySettings().HighContrast() << "}" << std::endl;
    }
    else if (argc == 3 && !wcscmp(argv[1], L"listen")) listen((HWND)std::stoull(argv[2]));
    else if (argc == 2 && !wcscmp(argv[1], L"fixture")) recognize(true, L"amber maple garden");
    else if (argc == 3 && !wcscmp(argv[1], L"recap")) recognize(false, argv[2]);
    else return 1;
    return 0;
} catch (...) {
    return 2;
}
