// Synthetic callback tests. No device or permission request.
#import "../src/capture.m"
#include <assert.h>

int main(void) {
    @autoreleasepool {
        MeetyDevice *device = [MeetyDevice new];
        MeetyBuffer *q = device->queue = [MeetyBuffer new];
        void *handle = (__bridge void *)device;
        float stereo[] = {1, -1, .5, 1, .25, .75};
        AudioBufferList data = {1, {{2, sizeof(stereo), stereo}}};
        float out[4];
        // Force both sides of the ring to cross the end in one packet.
        q->written = q->consumed = Capacity - 1;
        ingest(q, &data);
        assert(meety_read(handle, out, 2, false) == 2);
        assert(out[0] == 0 && out[1] == .75);
        assert(meety_read(handle, out, 4, false) == 1 && out[0] == .5);
        assert(meety_read(handle, out, 4, false) == 0);

        float left[] = {.25, .5}, right[] = {.75, .25};
        AudioBufferList *planes = calloc(1, sizeof(AudioBufferList) + sizeof(AudioBuffer));
        planes->mNumberBuffers = 2;
        planes->mBuffers[0] = (AudioBuffer){1, sizeof(left), left};
        planes->mBuffers[1] = (AudioBuffer){1, sizeof(right), right};
        ingest(q, planes);
        assert(meety_read(handle, out, 4, false) == 2 && out[0] == .5 && out[1] == .375);
        planes->mBuffers[1].mDataByteSize = sizeof(float);
        ingest(q, planes);
        assert(meety_read(handle, out, 4, false) == -2);
        free(planes);

        q->fault = 0;
        q->written = q->consumed + Capacity;
        ingest(q, &data);
        assert(meety_read(handle, out, 4, false) == -1);

        AudioStreamBasicDescription format = {
            .mFormatID = kAudioFormatLinearPCM, .mFormatFlags = kAudioFormatFlagIsFloat,
            .mSampleRate = 44100.5, .mChannelsPerFrame = 1, .mBitsPerChannel = 32,
            .mBytesPerFrame = 4
        };
        AudioStreamBasicDescription other = format;
        other.mReserved = 9;
        assert(matchingFormat(format, other));
        other.mSampleRate = 48000;
        assert(!matchingFormat(format, other));
        other = format;
        other.mChannelsPerFrame++;
        assert(!matchingFormat(format, other));
    }
}
