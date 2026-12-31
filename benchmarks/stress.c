#define _POSIX_C_SOURCE 200809L
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <pthread.h>

#define LANES 16
typedef double Block[LANES];
typedef struct {
    uint32_t *row, *index;
    double *weight;
} Links;
static uint32_t n, count, tiers, workers, *seeds, *offsets;
static Links inputs, customers;
static double *losses;

static uint64_t ns(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return 1000000000ULL * t.tv_sec + t.tv_nsec;
}
static void *read_array(size_t len, size_t width) {
    void *p = calloc(len, width);
    if (!p || fread(p, width, len, stdin) != len) exit(1);
    return p;
}
static Links read_links(size_t rows) {
    uint32_t *ptr = read_array(rows+1,4);
    for (size_t i=0; i<rows; i++) if (ptr[i]>ptr[i+1]) exit(1);
    uint32_t *idx = read_array(ptr[rows],4);
    for (size_t i=0; i<ptr[rows]; i++) if (idx[i]>=n) exit(1);
    return (Links){ptr,idx,read_array(ptr[rows],8)};
}
static inline void product(Links a, size_t i, const Block *restrict x, double *restrict sum) {
    memset(sum,0,sizeof(Block));
    for (size_t e=a.row[i]; e<a.row[i+1]; e++) {
        const double *v=x[a.index[e]];
        double w=a.weight[e];
        for (int k=0; k<LANES; k++) sum[k]=__builtin_fma(w,v[k],sum[k]);
    }
}
static void *run(void *id) {
    size_t span=((count+LANES-1)/LANES+workers-1)/workers*LANES;
    size_t first=(uintptr_t)id*span;
    Block *buf=calloc(4*(size_t)n,sizeof(Block));
    if (!buf) exit(1);
    Block *d=buf, *u=buf+n, *dn=buf+2*n, *un=buf+3*n;
    for (size_t b=first; b<first+span && b<count; b+=LANES) {
        size_t lanes=count-b<LANES?count-b:LANES;
        memset(d,0,n*sizeof(Block));
        for (size_t k=0;k<lanes;k++)
            for (int j=0;j<3;j++) d[seeds[3*(b+k)+j]][k]=1.;
        memcpy(u,d,n*sizeof(Block));
        for (size_t t=0;t<tiers;t++) {
            for (size_t i=0;i<n;i++) {
                Block worst={0}, tmp;
                for (size_t g=offsets[i];g<offsets[i+1];g++) {
                    product(inputs,g,d,tmp);
                    for (int k=0;k<LANES;k++)
                        if (tmp[k]>worst[k]) worst[k]=tmp[k];
                }
                product(customers,i,u,tmp);
                for (int k=0;k<LANES;k++) {
                    dn[i][k]=worst[k]>1.?1.:worst[k];
                    un[i][k]=tmp[k]>1.?1.:tmp[k];
                }
            }
            for (size_t k=0;k<lanes;k++)
                for (int j=0;j<3;j++) {
                    size_t i=seeds[3*(b+k)+j];
                    dn[i][k]=un[i][k]=1.;
                }
            Block *swap=d; d=dn; dn=swap;
            swap=u; u=un; un=swap;
        }
        for (size_t k=0;k<lanes;k++)
            for (size_t i=0;i<n;i++)
                losses[(b+k)*n+i]=d[i][k]>u[i][k]?d[i][k]:u[i][k];
    }
    free(buf);
    return NULL;
}
int main(void) {
    uint32_t *config=read_array(4,4);
    n=config[0]; count=config[1]; tiers=config[2]; workers=config[3];
    if (!workers || !count || !n) return 1;
    seeds=read_array(3*(size_t)count,4);
    for (size_t i=0;i<3*(size_t)count;i++) if (seeds[i]>=n) return 1;
    offsets=read_array((size_t)n+1,4);
    for (size_t i=0;i<n;i++) if (offsets[i]>offsets[i+1]) return 1;
    inputs=read_links(offsets[n]);
    customers=read_links(n);
    losses=calloc((size_t)n*count,sizeof(double));
    pthread_t *threads=calloc(workers,sizeof(pthread_t));
    if (!losses || !threads) return 1;
    for (int r=0;r<10;r++) {
        uint64_t start=ns();
        for (uintptr_t i=0;i<workers;i++)
            if (pthread_create(&threads[i],NULL,run,(void *)i)) return 1;
        for (size_t i=0;i<workers;i++) if (pthread_join(threads[i],NULL)) return 1;
        fprintf(stderr,"%llu\n",(unsigned long long)(ns()-start));
    }
    return fwrite(losses,8,(size_t)n*count,stdout)!=(size_t)n*count;
}
