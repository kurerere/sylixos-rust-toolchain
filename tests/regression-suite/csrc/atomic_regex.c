#include <regex.h>
#include <stdatomic.h>
#include <stddef.h>

int reg_atomic_add_test(int init, int delta) {
    _Atomic int counter = init;
    int prev = atomic_fetch_add(&counter, delta);
    int after = atomic_load(&counter);
    if (prev != init) {
        return -1;
    }
    return after;
}

int reg_regex_match_test(const char *pattern, const char *text) {
    regex_t re;
    int rc = regcomp(&re, pattern, REG_EXTENDED | REG_NOSUB);
    if (rc != 0) {
        return -1;
    }
    int matched = regexec(&re, text, 0, NULL, 0);
    regfree(&re);
    if (matched == 0) {
        return 1;
    }
    if (matched == REG_NOMATCH) {
        return 0;
    }
    return -2;
}
