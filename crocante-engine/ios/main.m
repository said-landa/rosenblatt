#import <Foundation/Foundation.h>

extern void rosenblatt_main(const char *save_directory) __attribute__((noreturn));

int main(int argc, char *argv[]) {
    @autoreleasepool {
        NSURL *save_directory = [[NSFileManager defaultManager]
            URLForDirectory:NSApplicationSupportDirectory
            inDomain:NSUserDomainMask
            appropriateForURL:nil
            create:YES
            error:NULL];
        rosenblatt_main(save_directory.fileSystemRepresentation);
    }
}
