/* Compile the same CLI into an embedded helper, with cancellation from ztools. */
#define main pixelshift_main
#include "src/main.c"
#undef main

#include <pthread.h>
#include <stdatomic.h>

static atomic_bool finished;

static void *watch_cancel(void *context)
{
    const char *path = context;
    struct timespec interval = {0, 50000000};
    while (!atomic_load_explicit(&finished, memory_order_relaxed)) {
        if (access(path, F_OK) == 0) {
            raise(SIGINT);
            break;
        }
        nanosleep(&interval, NULL);
    }
    return NULL;
}

int main(int argc, char **argv)
{
    setvbuf(stdout, NULL, _IOLBF, 0);
    const char *sentinel = getenv("ZTOOLS_PIXELSHIFT_CANCEL");
    pthread_t watcher;
    int monitoring = sentinel && pthread_create(&watcher, NULL, watch_cancel, (void *)sentinel) == 0;
    int status = pixelshift_main(argc, argv);
    atomic_store_explicit(&finished, 1, memory_order_relaxed);
    if (monitoring) pthread_join(watcher, NULL);
    return status;
}
