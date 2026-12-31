#define _POSIX_C_SOURCE 200809L
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

static uint64_t ns(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return 1000000000ULL * t.tv_sec + t.tv_nsec;
}

int main(void) {
    uint32_t n, m;
    if (fread(&n, 4, 1, stdin) != 1 || fread(&m, 4, 1, stdin) != 1) return 1;
    uint32_t *row = calloc((size_t)n + 1, 4), *col = calloc(m, 4);
    double *w = calloc(n, 8), *base = calloc(n, 8), *x = calloc(n, 8), *y = calloc(n, 8);
    if (!row || !col || !w || !base || !x || !y ||
        fread(row, 4, (size_t)n + 1, stdin) != (size_t)n + 1 ||
        fread(col, 4, m, stdin) != m || row[0] || row[n] != m) return 1;
    for (uint32_t i = 0; i < n; i++) {
        if (row[i+1] < row[i] || row[i+1] > m) return 1;
        base[i] = row[i+1] - row[i];
        w[i] = 0.85 / (base[i] ? base[i] : 1.0);
        for (uint32_t j = row[i]; j < row[i+1]; j++) {
            if (col[j] >= n) return 1;
        }
    }
    for (int run = 0; run < 10; run++) {
        memcpy(x, base, n * sizeof(double));
        uint64_t start = ns();
        for (int step = 0; step < 16; step++) {
            for (uint32_t i = 0; i < n; i++) {
                double sum = 0.0;
                for (uint32_t k = row[i]; k < row[i+1]; k++)
                    sum += x[col[k]];
                y[i] = base[i] + w[i] * sum;
            }
            double *tmp = x; x = y; y = tmp;
        }
        fprintf(stderr, "%llu\n", (unsigned long long)(ns() - start));
    }
    return fwrite(x, 8, n, stdout) != n;
}
