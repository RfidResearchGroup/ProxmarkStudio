// Stdout/stderr capture helpers for the native Proxmark3 flasher.
//
// `pm3_flash()` prints its progress and errors through the client's normal
// stdout/stderr streams.  The Rust side redirects both streams into an
// anonymous pipe for the duration of the call, drains it from a reader thread,
// and forwards the chunks to the frontend.  Keeping the platform-specific
// descriptor plumbing here avoids depending on CRT extensions from Rust.
#include <stdio.h>
#include <stdlib.h>

#ifdef _WIN32
#include <fcntl.h>
#include <io.h>
#else
#include <fcntl.h>
#include <unistd.h>
#endif

static int g_saved_stdout = -1;
static int g_saved_stderr = -1;
static int g_capture_fd = -1;

#ifdef _WIN32
#define PM3STUDIO_DUP _dup
#define PM3STUDIO_DUP2(from, to) (_dup2((from), (to)) == 0 ? 0 : -1)
#define PM3STUDIO_CLOSE _close
#define PM3STUDIO_READ _read
#define PM3STUDIO_FILENO _fileno
#else
#define PM3STUDIO_DUP dup
#define PM3STUDIO_DUP2(from, to) (dup2((from), (to)) < 0 ? -1 : 0)
#define PM3STUDIO_CLOSE close
#define PM3STUDIO_READ read
#define PM3STUDIO_FILENO fileno
#endif

static int close_pipe(int fds[2]) {
    PM3STUDIO_CLOSE(fds[0]);
    PM3STUDIO_CLOSE(fds[1]);
    return -1;
}

// A GUI build can start without valid standard streams.  Give the stream a
// real descriptor first so dup2() has a target; the descriptor is redirected
// to the capture pipe immediately afterwards.
static int ensure_stream(FILE *stream, const char *null_device) {
    if (PM3STUDIO_FILENO(stream) < 0) {
        if (freopen(null_device, "w", stream) == NULL) {
            return -1;
        }
    }
    return PM3STUDIO_FILENO(stream);
}

int pm3studio_capture_begin(void) {
    int fds[2];
    int stdout_target;
    int stderr_target;

    if (g_capture_fd >= 0 || g_saved_stdout >= 0 || g_saved_stderr >= 0) {
        return -1;
    }

    fflush(stdout);
    fflush(stderr);
#ifdef _WIN32
    stdout_target = ensure_stream(stdout, "NUL");
    stderr_target = ensure_stream(stderr, "NUL");
    if (stdout_target < 0 || stderr_target < 0) {
        return -1;
    }
    if (_pipe(fds, 65536, _O_BINARY) != 0) {
        return -1;
    }
#else
    stdout_target = ensure_stream(stdout, "/dev/null");
    stderr_target = ensure_stream(stderr, "/dev/null");
    if (stdout_target < 0 || stderr_target < 0) {
        return -1;
    }
    if (pipe(fds) != 0) {
        return -1;
    }
#endif

    g_saved_stdout = PM3STUDIO_DUP(stdout_target);
    g_saved_stderr = PM3STUDIO_DUP(stderr_target);
    if (g_saved_stdout < 0 || g_saved_stderr < 0) {
        if (g_saved_stdout >= 0) {
            PM3STUDIO_CLOSE(g_saved_stdout);
        }
        if (g_saved_stderr >= 0) {
            PM3STUDIO_CLOSE(g_saved_stderr);
        }
        g_saved_stdout = -1;
        g_saved_stderr = -1;
        return close_pipe(fds);
    }

    if (PM3STUDIO_DUP2(fds[1], stdout_target) != 0 ||
        PM3STUDIO_DUP2(fds[1], stderr_target) != 0) {
        PM3STUDIO_DUP2(g_saved_stdout, stdout_target);
        PM3STUDIO_DUP2(g_saved_stderr, stderr_target);
        PM3STUDIO_CLOSE(g_saved_stdout);
        PM3STUDIO_CLOSE(g_saved_stderr);
        g_saved_stdout = -1;
        g_saved_stderr = -1;
        return close_pipe(fds);
    }

    // Both standard streams now own the write end.
    PM3STUDIO_CLOSE(fds[1]);
    g_capture_fd = fds[0];
    return g_capture_fd;
}

int pm3studio_capture_end(void) {
    int stdout_target;
    int stderr_target;

    if (g_saved_stdout < 0 || g_saved_stderr < 0) {
        return -1;
    }

    fflush(stdout);
    fflush(stderr);
    stdout_target = PM3STUDIO_FILENO(stdout);
    stderr_target = PM3STUDIO_FILENO(stderr);
    PM3STUDIO_DUP2(g_saved_stdout, stdout_target);
    PM3STUDIO_DUP2(g_saved_stderr, stderr_target);
    PM3STUDIO_CLOSE(g_saved_stdout);
    PM3STUDIO_CLOSE(g_saved_stderr);
    g_saved_stdout = -1;
    g_saved_stderr = -1;

    // The pipe read end stays open for the reader thread; it observes EOF when
    // both write ends above were replaced.
    return 0;
}

int pm3studio_capture_read(int fd, char *buffer, int len) {
    if (fd < 0 || buffer == NULL || len <= 0) {
        return -1;
    }
    return (int)PM3STUDIO_READ(fd, buffer, (unsigned int)len);
}

void pm3studio_capture_close(int fd) {
    if (fd >= 0) {
        PM3STUDIO_CLOSE(fd);
    }
    if (fd == g_capture_fd) {
        g_capture_fd = -1;
    }
}
