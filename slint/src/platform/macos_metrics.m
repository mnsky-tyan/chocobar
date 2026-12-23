// macos_metrics.m - native macOS metrics for the Slint host using built-in
// system frameworks only (Mach host_statistics64, IOKit power sources, CoreAudio).
// temp_c and gpu report -1.0 honestly when unavailable without root/private APIs.

#import <AppKit/AppKit.h>
#import <AudioToolbox/AudioToolbox.h>
#import <CoreAudio/CoreAudio.h>
#import <Foundation/Foundation.h>
#import <IOKit/ps/IOPSKeys.h>
#import <IOKit/ps/IOPowerSources.h>

#include <mach/host_info.h>
#include <mach/mach.h>
#include <mach/mach_host.h>
#include <mach/vm_statistics.h>
#include <sys/sysctl.h>
#include <time.h>
#include <unistd.h>

typedef struct {
    double cpu;
    double ram;
    double temp_c;
    int volume;
    int batt_pct;
    int batt_ac;
    int batt_valid;
    double gpu;
    int pet_running;
    long long clock_now;
} MacMetrics;

static int g_cpuPrimed = 0;
static natural_t g_prevUser = 0, g_prevSys = 0, g_prevNice = 0, g_prevIdle = 0;
static uint64_t g_totalMem = 0;

static double readCpu(void) {
    host_cpu_load_info_data_t info;
    mach_msg_type_number_t count = HOST_CPU_LOAD_INFO_COUNT;
    kern_return_t kr = host_statistics(mach_host_self(), HOST_CPU_LOAD_INFO,
                                       (host_info_t)&info, &count);
    if (kr != KERN_SUCCESS) return -1.0;
    natural_t u = info.cpu_ticks[CPU_STATE_USER];
    natural_t s = info.cpu_ticks[CPU_STATE_SYSTEM];
    natural_t n = info.cpu_ticks[CPU_STATE_NICE];
    natural_t id = info.cpu_ticks[CPU_STATE_IDLE];
    if (!g_cpuPrimed) {
        g_prevUser = u; g_prevSys = s; g_prevNice = n; g_prevIdle = id;
        g_cpuPrimed = 1;
        return -1.0;
    }
    double du = (double)(natural_t)(u - g_prevUser);
    double ds = (double)(natural_t)(s - g_prevSys);
    double dn = (double)(natural_t)(n - g_prevNice);
    double di = (double)(natural_t)(id - g_prevIdle);
    g_prevUser = u; g_prevSys = s; g_prevNice = n; g_prevIdle = id;
    double tot = du + ds + dn + di;
    if (tot <= 0.0) return -1.0;
    double pct = ((du + ds + dn) * 100.0) / tot;
    return pct < 0.0 ? 0.0 : (pct > 100.0 ? 100.0 : pct);
}

static double readRam(void) {
    if (g_totalMem == 0) {
        size_t sz = sizeof(g_totalMem);
        sysctlbyname("hw.memsize", &g_totalMem, &sz, NULL, 0);
    }
    if (g_totalMem == 0) return -1.0;
    vm_size_t pageSize = 4096;
    host_page_size(mach_host_self(), &pageSize);
    vm_statistics64_data_t vm;
    mach_msg_type_number_t count = HOST_VM_INFO64_COUNT;
    if (host_statistics64(mach_host_self(), HOST_VM_INFO64,
                          (host_info64_t)&vm, &count) != KERN_SUCCESS) {
        return -1.0;
    }
    uint64_t usedPages = (uint64_t)vm.active_count +
                         (uint64_t)vm.wire_count +
                         (uint64_t)vm.compressor_page_count;
    double pct = ((double)usedPages * (double)pageSize * 100.0) / (double)g_totalMem;
    return pct < 0.0 ? 0.0 : (pct > 100.0 ? 100.0 : pct);
}

static void readBattery(int *pct, int *ac, int *valid) {
    *pct = 0; *ac = 0; *valid = 0;
    CFTypeRef blob = IOPSCopyPowerSourcesInfo();
    if (!blob) return;
    CFArrayRef list = IOPSCopyPowerSourcesList(blob);
    if (list) {
        CFIndex n = CFArrayGetCount(list);
        for (CFIndex i = 0; i < n; i++) {
            CFDictionaryRef d = IOPSGetPowerSourceDescription(blob, CFArrayGetValueAtIndex(list, i));
            if (!d) continue;
            CFNumberRef cur = (CFNumberRef)CFDictionaryGetValue(d, CFSTR(kIOPSCurrentCapacityKey));
            CFNumberRef max = (CFNumberRef)CFDictionaryGetValue(d, CFSTR(kIOPSMaxCapacityKey));
            int cval = 0, mval = 0;
            if (cur && max && CFNumberGetValue(cur, kCFNumberIntType, &cval) &&
                CFNumberGetValue(max, kCFNumberIntType, &mval) && mval > 0) {
                int p = (cval * 100) / mval;
                *pct = p < 0 ? 0 : (p > 100 ? 100 : p);
                CFStringRef st = (CFStringRef)CFDictionaryGetValue(d, CFSTR(kIOPSPowerSourceStateKey));
                *ac = (st && CFStringCompare(st, CFSTR(kIOPSACPowerValue), 0) == kCFCompareEqualTo) ? 1 : 0;
                *valid = 1;
                break;
            }
        }
        CFRelease(list);
    }
    CFRelease(blob);
}

static int readVolume(void) {
    AudioObjectPropertyAddress devAddr = {
        kAudioHardwarePropertyDefaultOutputDevice,
        kAudioObjectPropertyScopeGlobal,
        kAudioObjectPropertyElementMain
    };
    AudioDeviceID dev = kAudioObjectUnknown;
    UInt32 sz = sizeof(dev);
    if (AudioObjectGetPropertyData(kAudioObjectSystemObject, &devAddr, 0, NULL, &sz, &dev) != noErr ||
        dev == kAudioObjectUnknown) {
        return -1;
    }
    UInt32 muted = 0;
    AudioObjectPropertyAddress muteAddr = {
        kAudioDevicePropertyMute,
        kAudioDevicePropertyScopeOutput,
        kAudioObjectPropertyElementMain
    };
    sz = sizeof(muted);
    if (AudioObjectGetPropertyData(dev, &muteAddr, 0, NULL, &sz, &muted) == noErr && muted) {
        return 0;
    }
    Float32 vol = 0.0f;
    AudioObjectPropertyAddress volAddr = {
        kAudioHardwareServiceDeviceProperty_VirtualMainVolume,
        kAudioDevicePropertyScopeOutput,
        kAudioObjectPropertyElementMain
    };
    sz = sizeof(vol);
    if (AudioObjectGetPropertyData(dev, &volAddr, 0, NULL, &sz, &vol) != noErr) {
        return -1;
    }
    int p = (int)(vol * 100.0f + 0.5f);
    return p < 0 ? 0 : (p > 100 ? 100 : p);
}

static int petMatch(const char *path, NSRunningApplication *app) {
    if (!path || !*path || !app) return 0;
    NSString *want = [NSString stringWithUTF8String:path];
    if (!want.length) return 0;
    NSString *base = want.lastPathComponent;
    NSString *exe = app.executableURL.path ?: @"";
    NSString *bundle = app.bundleURL.path ?: @"";
    if ([exe isEqualToString:want] || [bundle isEqualToString:want]) return 1;
    if (base.length && [exe.lastPathComponent isEqualToString:base]) return 1;
    return 0;
}

void macMetricsPrime(void) {
    (void)readCpu();
}

void macMetricsPoll(MacMetrics *out) {
    if (!out) return;
    out->cpu = readCpu();
    out->ram = readRam();
    out->temp_c = -1.0;
    out->volume = readVolume();
    readBattery(&out->batt_pct, &out->batt_ac, &out->batt_valid);
    out->gpu = -1.0;
    out->pet_running = 0;
    out->clock_now = (long long)time(NULL);
}

int macPetUsable(const char *path) {
    return (path && *path && access(path, X_OK) == 0) ? 1 : 0;
}

int macPetRunning(const char *path) {
    if (!path || !*path) return 0;
    @autoreleasepool {
        for (NSRunningApplication *app in [NSWorkspace sharedWorkspace].runningApplications) {
            if (petMatch(path, app)) return 1;
        }
    }
    return 0;
}

int macPetStop(const char *path) {
    if (!path || !*path) return 0;
    int stopped = 0;
    @autoreleasepool {
        for (NSRunningApplication *app in [NSWorkspace sharedWorkspace].runningApplications) {
            if (petMatch(path, app)) {
                if ([app terminate]) stopped = 1;
            }
        }
    }
    return stopped;
}
