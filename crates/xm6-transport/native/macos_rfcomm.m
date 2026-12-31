// Puente Objective-C nativo sobre Apple IOBluetooth RFCOMM para macOS.
// Compilado únicamente en target_os = "macos" desde crates/xm6-transport/build.rs.

#import <Foundation/Foundation.h>
#import <IOBluetooth/IOBluetooth.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

static NSString *const kSonyMdrV2Uuid = @"956c7b26-d49a-4ba8-b03f-b17d393cb6e2";
static NSString *const kSonyMdrV1Uuid = @"96cc203e-5068-46ad-b32d-e316f5e069ba";

static IOBluetoothSDPUUID *xm6UuidFromString(NSString *uuidStr) {
    NSUUID *nsUuid = [[NSUUID alloc] initWithUUIDString:uuidStr];
    if (!nsUuid) {
        return nil;
    }
    uuid_t raw;
    [nsUuid getUUIDBytes:raw];
    return [IOBluetoothSDPUUID uuidWithBytes:raw length:16];
}

static NSString *xm6NormalizeAddress(NSString *addr) {
    if (!addr) {
        return @"";
    }
    return [[addr stringByReplacingOccurrencesOfString:@"-" withString:@":"] uppercaseString];
}

/// Delegado thread-safe de IOBluetoothRFCOMMChannel con cola de lectura basada en NSCondition.
@interface Xm6MacRfcommBridge : NSObject <IOBluetoothRFCOMMChannelDelegate>
@property (nonatomic, strong) IOBluetoothDevice *device;
@property (nonatomic, strong) IOBluetoothRFCOMMChannel *channel;
@property (nonatomic, strong) NSCondition *cond;
@property (nonatomic, strong) NSMutableData *rxBuffer;
@property (nonatomic, assign) BOOL closed;
@end

@implementation Xm6MacRfcommBridge

- (instancetype)init {
    self = [super init];
    if (self) {
        _cond = [[NSCondition alloc] init];
        _rxBuffer = [[NSMutableData alloc] init];
        _closed = NO;
    }
    return self;
}

- (void)rfcommChannelData:(IOBluetoothRFCOMMChannel *)rfcommChannel
                     data:(void *)dataPointer
                   length:(size_t)dataLength {
    (void)rfcommChannel;
    if (!dataPointer || dataLength == 0) {
        return;
    }
    [self.cond lock];
    [self.rxBuffer appendBytes:dataPointer length:dataLength];
    [self.cond signal];
    [self.cond unlock];
}

- (void)rfcommChannelClosed:(IOBluetoothRFCOMMChannel *)rfcommChannel {
    (void)rfcommChannel;
    [self.cond lock];
    self.closed = YES;
    [self.cond broadcast];
    [self.cond unlock];
}

@end

static void xm6WriteErr(char *errBuf, size_t errCap, NSString *msg) {
    if (!errBuf || errCap == 0) {
        return;
    }
    const char *utf8 = [msg UTF8String];
    if (!utf8) {
        utf8 = "IOBluetooth error";
    }
    snprintf(errBuf, errCap, "%s", utf8);
}

/// Devuelve un arreglo JSON recién asignado (`malloc`) con dispositivos emparejados en macOS.
char *xm6_macos_discover_devices_json(void) {
    @autoreleasepool {
        NSArray *paired = [IOBluetoothDevice pairedDevices];
        IOBluetoothSDPUUID *v2Uuid = xm6UuidFromString(kSonyMdrV2Uuid);
        IOBluetoothSDPUUID *v1Uuid = xm6UuidFromString(kSonyMdrV1Uuid);
        NSMutableArray *result = [NSMutableArray array];

        for (IOBluetoothDevice *dev in paired) {
            NSString *address = xm6NormalizeAddress([dev addressString]);
            if (address.length == 0) {
                continue;
            }
            NSString *name = [dev name];
            if (!name || name.length == 0) {
                name = address;
            }

            IOBluetoothSDPServiceRecord *v2Rec = v2Uuid ? [dev getServiceRecordForUUID:v2Uuid] : nil;
            IOBluetoothSDPServiceRecord *v1Rec = v1Uuid ? [dev getServiceRecordForUUID:v1Uuid] : nil;
            BOOL supportsV2 = (v2Rec != nil);
            BOOL supportsV1 = (v1Rec != nil);

            BluetoothRFCOMMChannelID chanId = 9;
            NSNumber *channelObj = [NSNull null];
            if (supportsV2) {
                if ([v2Rec getRFCOMMChannelID:&chanId] == kIOReturnSuccess) {
                    channelObj = @(chanId);
                } else {
                    channelObj = @(9);
                }
            }

            [result addObject:@{
                @"name": name,
                @"address": address,
                @"connected": @([dev isConnected]),
                @"supports_mdr_v2": @(supportsV2),
                @"supports_mdr_v1": @(supportsV1),
                @"rfcomm_channel": channelObj,
            }];
        }

        NSError *err = nil;
        NSData *jsonData = [NSJSONSerialization dataWithJSONObject:result options:0 error:&err];
        if (!jsonData) {
            return strdup("[]");
        }
        char *out = (char *)malloc(jsonData.length + 1);
        if (!out) {
            return NULL;
        }
        memcpy(out, jsonData.bytes, jsonData.length);
        out[jsonData.length] = '\0';
        return out;
    }
}

void xm6_macos_free_str(char *ptr) {
    if (ptr) {
        free(ptr);
    }
}

/// Abre un canal RFCOMM síncrono hacia `macStr` en el canal indicado (`channel == 0` intenta SDP o 9).
void *xm6_macos_rfcomm_open(const char *macStr, uint8_t channel, char *errBuf, size_t errCap) {
    @autoreleasepool {
        if (!macStr) {
            xm6WriteErr(errBuf, errCap, @"MAC address is null");
            return NULL;
        }
        NSString *addr = [NSString stringWithUTF8String:macStr];
        IOBluetoothDevice *device = [IOBluetoothDevice deviceWithAddressString:addr];
        if (!device) {
            xm6WriteErr(errBuf, errCap, [NSString stringWithFormat:@"IOBluetoothDevice not found for %@", addr]);
            return NULL;
        }

        BluetoothRFCOMMChannelID targetChan = channel;
        if (targetChan == 0) {
            IOBluetoothSDPUUID *v2Uuid = xm6UuidFromString(kSonyMdrV2Uuid);
            IOBluetoothSDPServiceRecord *rec = v2Uuid ? [device getServiceRecordForUUID:v2Uuid] : nil;
            if (!rec || [rec getRFCOMMChannelID:&targetChan] != kIOReturnSuccess) {
                targetChan = 9;
            }
        }

        Xm6MacRfcommBridge *bridge = [[Xm6MacRfcommBridge alloc] init];
        bridge.device = device;

        IOBluetoothRFCOMMChannel *rfcomm = nil;
        IOReturn ret = [device openRFCOMMChannelSync:&rfcomm
                                       withChannelID:targetChan
                                            delegate:bridge];
        if (ret != kIOReturnSuccess || !rfcomm) {
            xm6WriteErr(errBuf, errCap, [NSString stringWithFormat:
                @"IOBluetooth openRFCOMMChannelSync failed (IOReturn=0x%08x, channel=%u)",
                (unsigned)ret, (unsigned)targetChan]);
            return NULL;
        }

        bridge.channel = rfcomm;
        return (__bridge_retained void *)bridge;
    }
}

void xm6_macos_rfcomm_close(void *handle) {
    if (!handle) {
        return;
    }
    @autoreleasepool {
        Xm6MacRfcommBridge *bridge = (__bridge_transfer Xm6MacRfcommBridge *)handle;
        [bridge.cond lock];
        bridge.closed = YES;
        [bridge.cond broadcast];
        [bridge.cond unlock];
        if (bridge.channel) {
            [bridge.channel setDelegate:nil];
            [bridge.channel closeChannel];
            bridge.channel = nil;
        }
    }
}

int xm6_macos_rfcomm_is_connected(void *handle) {
    if (!handle) {
        return 0;
    }
    @autoreleasepool {
        Xm6MacRfcommBridge *bridge = (__bridge Xm6MacRfcommBridge *)handle;
        [bridge.cond lock];
        BOOL open = !bridge.closed && bridge.channel && [bridge.channel isOpen];
        [bridge.cond unlock];
        return open ? 1 : 0;
    }
}

int xm6_macos_rfcomm_write(void *handle, const uint8_t *data, size_t len) {
    if (!handle || (!data && len > 0)) {
        return -1;
    }
    @autoreleasepool {
        Xm6MacRfcommBridge *bridge = (__bridge Xm6MacRfcommBridge *)handle;
        [bridge.cond lock];
        BOOL closed = bridge.closed;
        IOBluetoothRFCOMMChannel *chan = bridge.channel;
        [bridge.cond unlock];

        if (closed || !chan || ![chan isOpen]) {
            return -2;
        }
        size_t offset = 0;
        while (offset < len) {
            UInt16 chunk = (UInt16)((len - offset) > 512 ? 512 : (len - offset));
            IOReturn ret = [chan writeSync:(void *)(data + offset) length:chunk];
            if (ret != kIOReturnSuccess) {
                return -1;
            }
            offset += chunk;
        }
        return 0;
    }
}

/// Devuelve >0 bytes leídos, 0 en timeout, -2 si cerrado/desconectado, -1 en error de argumento.
int xm6_macos_rfcomm_read_timeout(void *handle, uint8_t *buf, size_t cap, uint64_t timeoutMs) {
    if (!handle || !buf || cap == 0) {
        return -1;
    }
    @autoreleasepool {
        Xm6MacRfcommBridge *bridge = (__bridge Xm6MacRfcommBridge *)handle;
        NSDate *deadline = [NSDate dateWithTimeIntervalSinceNow:((double)timeoutMs / 1000.0)];

        while (YES) {
            [bridge.cond lock];
            if (bridge.rxBuffer.length > 0) {
                size_t toRead = bridge.rxBuffer.length < cap ? bridge.rxBuffer.length : cap;
                memcpy(buf, bridge.rxBuffer.bytes, toRead);
                [bridge.rxBuffer replaceBytesInRange:NSMakeRange(0, toRead) withBytes:NULL length:0];
                [bridge.cond unlock];
                return (int)toRead;
            }
            if (bridge.closed) {
                [bridge.cond unlock];
                return -2;
            }
            NSTimeInterval remaining = [deadline timeIntervalSinceNow];
            if (remaining <= 0.0) {
                [bridge.cond unlock];
                return 0;
            }
            NSTimeInterval slice = remaining < 0.02 ? remaining : 0.02;
            NSDate *sliceEnd = [NSDate dateWithTimeIntervalSinceNow:slice];
            [bridge.cond unlock];

            // Permite despachar callbacks IOBluetoothRFCOMMChannelDelegate en hilos CLI/daemon sin AppKit.
            [[NSRunLoop currentRunLoop] runMode:NSDefaultRunLoopMode beforeDate:sliceEnd];
            [bridge.cond lock];
            if (bridge.rxBuffer.length == 0 && !bridge.closed && [sliceEnd timeIntervalSinceNow] > 0.0) {
                [bridge.cond waitUntilDate:sliceEnd];
            }
            [bridge.cond unlock];
        }
    }
}
