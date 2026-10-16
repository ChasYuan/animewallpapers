#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <malloc.h>
#include <pthread.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/file.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>

/* 仅随本批测试进程加载；不拦截malloc、不输出地址／路径、不开全局服务。 */
#define MAX_XML 65536
#define MAX_SAMPLES 1024
static int directory_fd = -1;
static int trim_enabled;
static unsigned long long start_ticks;
struct sink { int fd; size_t bytes; };
static ssize_t bounded_write(void *opaque, const char *data, size_t length) {
    struct sink *sink = opaque;
    if (length > MAX_XML - sink->bytes) { errno = EFBIG; return -1; }
    size_t done = 0;
    while (done < length) {
        ssize_t written = write(sink->fd, data + done, length - done);
        if (written < 0 && errno == EINTR) continue;
        if (written <= 0) return -1;
        done += (size_t)written;
    }
    sink->bytes += done;
    return (ssize_t)done;
}
static unsigned long long nanoseconds(clockid_t kind) {
    struct timespec stamp;
    if (clock_gettime(kind, &stamp)) return 0;
    return (unsigned long long)stamp.tv_sec * 1000000000ULL + (unsigned long long)stamp.tv_nsec;
}
static int quota(unsigned long long *index) {
    int fd = openat(directory_fd, ".quota", O_RDWR | O_CLOEXEC | O_NOFOLLOW);
    if (fd < 0) return -1;
    struct stat stat;
    uint64_t count;
    int ok = fstat(fd, &stat) == 0 && S_ISREG(stat.st_mode) && stat.st_nlink == 1 && stat.st_size == 8;
    if (!ok || flock(fd, LOCK_EX)) { close(fd); return -1; }
    ok = pread(fd, &count, sizeof(count), 0) == sizeof(count) && count < MAX_SAMPLES;
    if (ok) {
        ++count;
        ok = pwrite(fd, &count, sizeof(count), 0) == sizeof(count);
        *index = count;
    }
    flock(fd, LOCK_UN);
    close(fd);
    return ok ? 0 : -1;
}
static int snapshot(unsigned iteration) {
    unsigned long long index;
    if (quota(&index)) return -1;
    char pending[80], published[80];
    snprintf(pending, sizeof(pending), "sample-%llu-%ld.pending", index, (long)getpid());
    snprintf(published, sizeof(published), "sample-%llu-%ld.xml", index, (long)getpid());
    int fd = openat(directory_fd, pending, O_WRONLY | O_CREAT | O_EXCL | O_CLOEXEC | O_NOFOLLOW, 0600);
    if (fd < 0) return -1;
    struct sink sink = {fd, 0};
    cookie_io_functions_t functions = {.write = bounded_write};
    FILE *stream = fopencookie(&sink, "w", functions);
    if (!stream) { close(fd); unlinkat(directory_fd, pending, 0); return -1; }
    char buffer[16384];
    setvbuf(stream, buffer, _IOFBF, sizeof(buffer));
    unsigned long long trim_start = nanoseconds(CLOCK_MONOTONIC);
    int trim_result = trim_enabled && iteration % 6 == 0 ? malloc_trim(0) : -1;
    unsigned long long trim_ns = nanoseconds(CLOCK_MONOTONIC) - trim_start;
    fprintf(stream, "<observer format=\"1\" marker=\"ANIMEWALLPAPER_ALLOCATOR_OBSERVER_V1\" pid=\"%ld\" start_ticks=\"%llu\" realtime_ns=\"%llu\" monotonic_ns=\"%llu\" trim_enabled=\"%d\" trim_result=\"%d\" trim_ns=\"%llu\">\n", (long)getpid(), start_ticks, nanoseconds(CLOCK_REALTIME), nanoseconds(CLOCK_MONOTONIC), trim_enabled, trim_result, trim_ns);
    int ok = malloc_info(0, stream) == 0;
    fprintf(stream, "</observer>\n");
    ok = fflush(stream) == 0 && !ferror(stream) && ok;
    ok = fclose(stream) == 0 && ok;
    close(fd);
    if (ok) ok = linkat(directory_fd, pending, directory_fd, published, 0) == 0;
    unlinkat(directory_fd, pending, 0);
    return ok ? 0 : -1;
}
static void *observe(void *unused) {
    (void)unused;
    for (unsigned iteration = 1; iteration <= 400; ++iteration) {
        struct timespec interval = {5, 0};
        while (nanosleep(&interval, &interval) && errno == EINTR) {}
        if (snapshot(iteration)) break;
    }
    close(directory_fd);
    return NULL;
}
__attribute__((constructor)) static void initialize(void) {
    const char *mode = getenv("ANIMEWALLPAPER_ALLOCATOR_MODE");
    const char *root = getenv("ANIMEWALLPAPER_ALLOCATOR_ROOT");
    const char *directory = getenv("ANIMEWALLPAPER_ALLOCATOR_DIRECTORY");
    if (!mode || !root || !directory || directory[0] != '/' || (strcmp(mode, "observe") && strcmp(mode, "trim"))) return;
    char executable[4096];
    ssize_t length = readlink("/proc/self/exe", executable, sizeof(executable) - 1);
    if (length <= 0) return;
    executable[length] = 0;
    const char *basename = strrchr(executable, '/');
    if (strcmp(executable, root) && (!basename || strcmp(basename + 1, "WebKitWebProcess"))) return;
    char stat_buffer[2048];
    int stat_fd = open("/proc/self/stat", O_RDONLY | O_CLOEXEC);
    if (stat_fd < 0) return;
    length = read(stat_fd, stat_buffer, sizeof(stat_buffer) - 1);
    close(stat_fd);
    if (length <= 0) return;
    stat_buffer[length] = 0;
    char *tail = strrchr(stat_buffer, ')'), *save = NULL;
    if (!tail || tail[1] != ' ') return;
    char *token = strtok_r(tail + 2, " ", &save);
    for (int i = 0; i < 19 && token; ++i) token = strtok_r(NULL, " ", &save);
    if (!token) return;
    char *end = NULL;
    start_ticks = strtoull(token, &end, 10);
    if (!start_ticks || !end || *end) return;
    directory_fd = open(directory, O_RDONLY | O_DIRECTORY | O_CLOEXEC | O_NOFOLLOW);
    if (directory_fd < 0) return;
    trim_enabled = strcmp(mode, "trim") == 0;
    pthread_t thread;
    if (pthread_create(&thread, NULL, observe, NULL)) { close(directory_fd); return; }
    pthread_detach(thread);
}
