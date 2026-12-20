/* The C side of the fixture: what `src/lib.rs` exports. */
#include <stdint.h>

struct span {
    int start;
    int len;
};

uint32_t tally_sum(const char *text);
int clamp(int value, int low, int high);
double average(double a, double b);
int digits(int n);
int ratio(int a, int b);
int parse_level(const char *text);
int span_end(struct span span);
