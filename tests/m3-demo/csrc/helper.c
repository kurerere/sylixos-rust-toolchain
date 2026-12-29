#include <stdint.h>

#ifdef __SYLIXOS__
#include <SylixOS.h>
#include <sys/socket.h>
#endif

int32_t m3_c_helper_mix(int32_t a, int32_t b) {
    return (a * 31) ^ b;
}

int32_t m3_c_abi_check(void) {
    char neg = (char)-1;
    if ((int)neg != -1) {
        return -1;
    }
#ifdef __SYLIXOS__
    if (sizeof(struct sockaddr) != 28) {
        return -2;
    }
#endif
    return 0;
}
