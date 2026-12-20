/* A C program that calls the port through its C ABI. In rattleify's own tests on GitHub,
   Rattle builds the port, joins it under this program and runs it. */
#include <stdio.h>

#include "include/tally.h"

int main(void) {
    int wrong = 0;
    wrong += tally_sum("Hi") != 2337u;
    wrong += tally_sum(NULL) != 0u;
    wrong += clamp(100, 255, -1) != 255;
    wrong += average(1.0, 2.0) != 1.5;
    wrong += digits(12345) != 5;
    wrong += ratio(7, 2) != 3;
    wrong += parse_level("7") != 7;
    wrong += parse_level("12") != -1;
    wrong += span_end((struct span){2, 3}) != 5;
    printf("tally_sum(\"Hi\") = %u, digits(12345) = %d, wrong answers: %d\n",
           tally_sum("Hi"), digits(12345), wrong);
    return wrong;
}
