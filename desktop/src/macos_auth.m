#import <Foundation/Foundation.h>
#import <LocalAuthentication/LocalAuthentication.h>
#include <stddef.h>
#include <stdio.h>

/// Native macOS LocalAuthentication entry point compiled directly into Mark.app.
/// Uses `LAPolicyDeviceOwnerAuthentication`, which supports Touch ID, Apple Watch,
/// and macOS login password fallback, showing Mark's own app icon in the system sheet.
///
/// Returns:
///   1  -> authenticated successfully
///   0  -> cancelled or denied (localized message written to err_buf)
///  -1  -> policy unavailable (localized message written to err_buf)
int mark_macos_authenticate(const char *reason_utf8, char *err_buf, size_t err_buf_len) {
    @autoreleasepool {
        LAContext *ctx = [[LAContext alloc] init];
        NSError *canErr = nil;
        LAPolicy policy = LAPolicyDeviceOwnerAuthentication;

        if (![ctx canEvaluatePolicy:policy error:&canErr]) {
            if (err_buf && err_buf_len > 0) {
                const char *msg = canErr.localizedDescription.UTF8String;
                if (!msg || msg[0] == '\0') {
                    msg = "Autenticazione biometrica non disponibile su questo Mac.";
                }
                snprintf(err_buf, err_buf_len, "%s", msg);
            }
            return -1;
        }

        NSString *reason = nil;
        if (reason_utf8 && reason_utf8[0] != '\0') {
            reason = [NSString stringWithUTF8String:reason_utf8];
        }
        if (!reason) {
            reason = @"Sblocca la nota protetta";
        }

        dispatch_semaphore_t sema = dispatch_semaphore_create(0);
        __block int result = 0;
        __block NSString *errText = nil;

        [ctx evaluatePolicy:policy localizedReason:reason reply:^(BOOL success, NSError * _Nullable error) {
            if (success) {
                result = 1;
            } else {
                result = 0;
                if (error != nil && error.localizedDescription != nil) {
                    errText = [error.localizedDescription copy];
                }
            }
            dispatch_semaphore_signal(sema);
        }];

        dispatch_semaphore_wait(sema, DISPATCH_TIME_FOREVER);

        if (result != 1 && err_buf && err_buf_len > 0) {
            const char *msg = errText.UTF8String;
            if (!msg || msg[0] == '\0') {
                msg = "Autenticazione annullata.";
            }
            snprintf(err_buf, err_buf_len, "%s", msg);
        }
        return result;
    }
}
