#import <AVFoundation/AVFoundation.h>
#import <CoreAudio/CoreAudio.h>
#import <CoreAudio/AudioHardwareTapping.h>
#import <CoreAudio/CATapDescription.h>
#include <stdatomic.h>
#include <unistd.h>

// Each device has one audio producer and one Rust reader. The realtime path
// never blocks, allocates, or calls into the async runtime.
enum { Capacity = 1 << 19 };
@interface MeetyBuffer : NSObject {
@public
    float samples[Capacity];
    _Atomic uint64_t written, consumed;
    _Atomic int fault;
    double rate;
}
@end
@implementation MeetyBuffer
@end

static void ingest(MeetyBuffer *q, const AudioBufferList *list) {
    if (!list || !list->mNumberBuffers) return;
    const AudioBuffer *b = list->mBuffers;
    if (!b->mNumberChannels || !b->mDataByteSize) return;
    unsigned frames = b->mDataByteSize / (sizeof(float) * b->mNumberChannels);
    uint64_t pos = atomic_load(&q->written);
    if (pos + frames - atomic_load(&q->consumed) > Capacity) {
        atomic_store(&q->fault, -1);
        return;
    }
    unsigned channels = 0;
    for (unsigned i = 0; i < list->mNumberBuffers; ++i) {
        const AudioBuffer *part = &b[i];
        unsigned n = part->mNumberChannels;
        if (!n || part->mDataByteSize != frames * sizeof(float) * n) {
            atomic_store(&q->fault, -2);
            return;
        }
        channels += n;
        const float *data = part->mData;
        for (unsigned f = 0; f < frames; ++f) {
            float sum = 0;
            if (data) for (unsigned c = 0; c < n; ++c) sum += *data++;
            unsigned slot = (pos + f) & (Capacity - 1);
            q->samples[slot] = (i ? q->samples[slot] : 0) + sum;
        }
    }
    for (unsigned f = 0; f < frames; ++f) q->samples[(pos + f) & (Capacity - 1)] /= channels;
    atomic_store(&q->written, pos + frames);
}

static OSStatus readProperty(AudioObjectID obj, AudioObjectPropertySelector key,
                             AudioObjectPropertyScope scope, void *out, UInt32 size) {
    AudioObjectPropertyAddress a = {key, scope, kAudioObjectPropertyElementMain};
    return AudioObjectGetPropertyData(obj, &a, 0, NULL, &size, out);
}

int meety_mic_access(bool request) {
    @autoreleasepool {
        AVAuthorizationStatus state = [AVCaptureDevice authorizationStatusForMediaType:AVMediaTypeAudio];
        if (request && state == AVAuthorizationStatusNotDetermined) {
            [AVCaptureDevice requestAccessForMediaType:AVMediaTypeAudio completionHandler:^(BOOL allowed) {
                (void)allowed;
            }];
        }
        return (int)state;
    }
}

int meety_input_users(int *out, unsigned capacity) {
    AudioObjectPropertyAddress a = {kAudioHardwarePropertyProcessObjectList,
        kAudioObjectPropertyScopeGlobal, kAudioObjectPropertyElementMain};
    UInt32 bytes = 0;
    if (AudioObjectGetPropertyDataSize(kAudioObjectSystemObject, &a, 0, NULL, &bytes)) return -1;
    if (!bytes) return 0;
    AudioObjectID *ids = malloc(bytes);
    if (!ids) return -1;
    if (AudioObjectGetPropertyData(kAudioObjectSystemObject, &a, 0, NULL, &bytes, ids)) {
        free(ids);
        return -1;
    }
    unsigned count = 0, readable = 0;
    for (unsigned i = 0; i < bytes / sizeof(*ids); i++) {
        pid_t pid;
        UInt32 active;
        if (readProperty(ids[i], kAudioProcessPropertyPID, a.mScope, &pid, sizeof(pid)) ||
            readProperty(ids[i], kAudioProcessPropertyIsRunningInput, a.mScope, &active, sizeof(active))) continue;
        readable++;
        if (active && pid > 0 && pid != getpid() && count < capacity) out[count++] = pid;
    }
    free(ids);
    return readable ? (int)count : -1;
}

static bool usable(AudioStreamBasicDescription f) {
    return f.mFormatID == kAudioFormatLinearPCM && (f.mFormatFlags & kAudioFormatFlagIsFloat)
        && f.mBitsPerChannel == 32 && f.mChannelsPerFrame && f.mSampleRate >= 8000 && f.mSampleRate <= 192000;
}

static bool matchingFormat(AudioStreamBasicDescription a, AudioStreamBasicDescription b) {
    return usable(b) && b.mSampleRate == a.mSampleRate &&
        b.mChannelsPerFrame == a.mChannelsPerFrame && b.mFormatFlags == a.mFormatFlags &&
        b.mBytesPerFrame == a.mBytesPerFrame && b.mFramesPerPacket == a.mFramesPerPacket &&
        b.mBytesPerPacket == a.mBytesPerPacket;
}

@interface MeetyDevice : NSObject {
@public
    MeetyBuffer *queue;
    AVAudioEngine *engine;
    AudioObjectID tap, device, inputStream;
    AudioDeviceIOProcID proc;
    AudioStreamBasicDescription initial;
    id observer;
}
@end
@implementation MeetyDevice
- (void)dealloc {
    if (observer) [NSNotificationCenter.defaultCenter removeObserver:observer];
    if (engine) {
        [engine stop];
        [engine.inputNode removeTapOnBus:0];
    }
    if (proc) {
        AudioDeviceStop(device, proc);
        AudioDeviceDestroyIOProcID(device, proc);
    }
    if (device) AudioHardwareDestroyAggregateDevice(device);
    if (tap) AudioHardwareDestroyProcessTap(tap);
}

- (OSStatus)startMicrophone {
    AVAudioEngine *source = [AVAudioEngine new];
    AVAudioInputNode *input = source.inputNode;
    AVAudioFormat *format = [input outputFormatForBus:0];
    if (!format || !usable(*format.streamDescription)) return -2;
    MeetyBuffer *sink = queue;
    sink->rate = format.sampleRate;
    [input installTapOnBus:0 bufferSize:1024 format:format block:^(AVAudioPCMBuffer *pcm, AVAudioTime *time) {
        (void)time;
        if (pcm.format.sampleRate != sink->rate || pcm.format.commonFormat != AVAudioPCMFormatFloat32)
            atomic_store(&sink->fault, -2);
        else ingest(sink, pcm.audioBufferList);
    }];
    engine = source;
    observer = [NSNotificationCenter.defaultCenter addObserverForName:AVAudioEngineConfigurationChangeNotification
        object:source queue:nil usingBlock:^(__unused NSNotification *note) { atomic_store(&sink->fault, -2); }];
    NSError *error = nil;
    return [source startAndReturnError:&error] ? 0 : (OSStatus)(error.code ?: -3);
}

- (OSStatus)startPlayback {
    CATapDescription *description = [[CATapDescription alloc] initMonoGlobalTapButExcludeProcesses:@[]];
    description.name = @"Meetlocal meeting audio";
    description.privateTap = YES;
    OSStatus result = AudioHardwareCreateProcessTap(description, &tap);
    if (result) return result;
    NSDictionary *config = @{
        @kAudioAggregateDeviceUIDKey: NSUUID.UUID.UUIDString,
        @kAudioAggregateDeviceNameKey: @"Meetlocal input",
        @kAudioAggregateDeviceIsPrivateKey: @YES,
        @kAudioAggregateDeviceTapAutoStartKey: @NO,
        @kAudioAggregateDeviceTapListKey: @[@{
            @kAudioSubTapUIDKey: description.UUID.UUIDString,
            @kAudioSubTapDriftCompensationKey: @YES
        }]
    };
    result = AudioHardwareCreateAggregateDevice((__bridge CFDictionaryRef)config, &device);
    if (result) return result;
    for (int attempt = 0; attempt < 100; ++attempt) {
        result = readProperty(device, kAudioDevicePropertyStreams, kAudioObjectPropertyScopeInput,
                              &inputStream, sizeof(inputStream));
        if (!result && inputStream)
            result = readProperty(inputStream, kAudioStreamPropertyVirtualFormat, kAudioObjectPropertyScopeGlobal,
                                  &initial, sizeof(initial));
        if (!result && usable(initial)) break;
        usleep(20000);
    }
    if (result || !usable(initial)) return result ?: -2;
    MeetyBuffer *sink = queue;
    sink->rate = initial.mSampleRate;
    result = AudioDeviceCreateIOProcIDWithBlock(&proc, device, NULL,
        ^(__unused const AudioTimeStamp *now, const AudioBufferList *data,
          __unused const AudioTimeStamp *inTime, __unused AudioBufferList *output,
          __unused const AudioTimeStamp *outTime) { ingest(sink, data); });
    return result ?: AudioDeviceStart(device, proc);
}
@end

void *meety_open(bool playback, double *rate, int *error) {
    @autoreleasepool {
        @try {
            MeetyDevice *session = [MeetyDevice new];
            session->queue = [MeetyBuffer new];
            *error = playback ? [session startPlayback] : [session startMicrophone];
            if (*error) return NULL;
            *rate = session->queue->rate;
            return (__bridge_retained void *)session;
        } @catch (__unused NSException *exception) {
            *error = -3;
            return NULL;
        }
    }
}

int meety_read(void *opaque, float *out, unsigned max, bool check) {
    MeetyDevice *session = (__bridge MeetyDevice *)opaque;
    MeetyBuffer *q = session->queue;
    if (check && session->device) {
        AudioStreamBasicDescription current;
        AudioStreamBasicDescription f = session->initial;
        if (readProperty(session->inputStream, kAudioStreamPropertyVirtualFormat, kAudioObjectPropertyScopeGlobal,
                         &current, sizeof(current)) || !matchingFormat(f, current)) return -2;
    }
    int fault = atomic_load(&q->fault);
    if (fault) return fault;
    uint64_t offset = atomic_load(&q->consumed);
    uint64_t ready = atomic_load(&q->written) - offset;
    unsigned count = (unsigned)MIN(ready, max);
    for (unsigned i = 0; i < count; i++) out[i] = q->samples[(offset + i) & (Capacity - 1)];
    atomic_store(&q->consumed, offset + count);
    return (int)count;
}

void meety_close(void *opaque) {
    @autoreleasepool { CFRelease(opaque); }
}
