/* C ABI of the Pinshuo mini fcitx5 frontend core (libpinshuo_mini_fcitx5_core.so, Rust cdylib). Hand-written, one-to-one with the #[no_mangle] functions in src/lib.rs.
 *
 * Division of labor: this library handles all the logic (Gateway address and connection, pinyin state machine, modifier checks, threads and timeouts); the C++ shell (../src) only turns fcitx5 objects into
 * the calls and callbacks below: keys come in; the preedit and candidate window are drawn out; commit, timers and return to the main thread.
 *
 * Threads: apart from PinshuoHost.poster_post and poster_free, all calls and callbacks run on fcitx5's main thread.
 * Panics do not cross the ABI: every entry point is wrapped in catch_unwind; on error it returns 0 / NULL and writes one line to stderr (function name only).
 *
 * Strings are NUL-terminated UTF-8, valid only for the duration of the call (the receiver copies them if it needs to keep them).
 * Logs and errors contain no pinyin, preedit, candidate or commit text.
 */
#ifndef PINSHUO_MINI_FCITX5_H
#define PINSHUO_MINI_FCITX5_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct PinshuoMini PinshuoMini; /* A plugin: the connection to the Gateway plus the shell's callback table */
typedef struct PinshuoIc PinshuoIc;     /* The pinyin for one input context */
typedef struct PinshuoTask PinshuoTask; /* A task to run on the main thread: the shell calls pinshuo_task_free exactly once after it gets the task; running it (pinshuo_task_run) is optional, at most once */

/* The preedit and candidate window to draw. When show is 0 it is cleared (other fields ignored); the preedit the user sees is underlined. */
typedef struct PinshuoView {
    int show;
    const char *preedit;
    int cursor; /* Byte offset in the preedit; -1 means no cursor is set */
    uint32_t n_candidates;
    const char *const *candidates; /* Current page, n_candidates entries */
    int highlight;                 /* Highlighted row, clamped to [0, n_candidates) */
    int n_labels;                  /* Selection key labels 1..n_labels */
} PinshuoView;

/* Callbacks implemented by the shell. ic is the ic_user the shell gave when it created the context (the shell's per-input-context object). */
typedef struct PinshuoHost {
    void (*render)(void *ic, const PinshuoView *view);
    void (*commit)(void *ic, const char *text);
    /* One-shot timer: runs task on the main thread after delay_us microseconds (the shell takes ownership of task, see PinshuoTask). Returns a handle; the core destroys it with cancel_timer (also after it has fired).
     * Precision must be 1 microsecond: with a precision argument of 0 to fcitx5's addTimeEvent, an 80 ms timer was measured to fire only after about 200 ms. */
    void *(*start_timer)(void *ic, uint64_t delay_us, PinshuoTask *task);
    void (*cancel_timer)(void *timer);
    /* Created on the main thread: a poster that "returns to the main thread for this input context" (holds a weak reference to the input context). */
    void *(*poster_new)(void *ic);
    /* Any thread: hands task to the main thread. If the input context has been destroyed or the scheduler torn down, the shell does not run it and only releases task. */
    void (*poster_post)(void *poster, PinshuoTask *task);
    void (*poster_free)(void *poster);
    /* level: 0 info, 1 warning, 2 error. The content has only method names, status codes and error codes; no pinyin, candidate or commit text. */
    void (*log)(int level, const char *msg);
} PinshuoHost;

/* ---- Plugin ---------------------------------------------------------------------------------------------------- */

/* Parses the Gateway address (environment variable PINSHUO_MINI_GATEWAY, then config file $XDG_CONFIG_HOME/pinshuo-mini/frontend.toml, then
 * unix:$XDG_RUNTIME_DIR/pinshuo-mini/gateway.sock), sets up the (lazy) connection and registers the shell's callback table (its contents are copied).
 * If the address is missing or invalid, returns NULL and writes the reason into err (NUL-terminated, truncated); it does not fall back to another address. A Gateway that is not running does not affect the return. */
PinshuoMini *pinshuo_mini_new(const PinshuoHost *host, char *err, size_t err_len);
/* Queries the Gateway's capabilities once (bounded by the call deadline) and writes the result into out: returns 1 on success ("pinyin=available" or "pinyin=unavailable ..."),
 * returns 0 on failure (with a one-line explanation). */
int pinshuo_mini_capabilities(PinshuoMini *mini, char *out, size_t out_len);
/* Close: afterwards the core calls none of the shell's callbacks (including poster_post and poster_free), and waits for all deliveries in progress to return.
 * The shell must call this before tearing down the scheduler and unloading the shell library, and must destroy every PinshuoIc in all input contexts before that. */
void pinshuo_mini_close(PinshuoMini *mini);
void pinshuo_mini_free(PinshuoMini *mini);

/* ---- Pinyin ---------------------------------------------------------------------------------------------------- */

/* ic_user: the first argument of the callbacks. */
PinshuoIc *pinshuo_ic_new(PinshuoMini *mini, void *ic_user);
/* Destroy: if a composition is still open, PinyinReset first, then close the session. */
void pinshuo_ic_free(PinshuoIc *ic);
/* One key press. sym is the key symbol; raw_states is the raw modifier bits (same as fcitx5's KeyState: Shift 1, Ctrl 4, Alt 8, Super 64, and so on;
 * keys with Shift, Ctrl, Alt, Super, Hyper or Meta go back to the application; CapsLock and NumLock do not count).
 * Returns 1: the key was handled (the shell calls filterAndAccept); 0: returned to the application. A release event returns 0. */
int pinshuo_ic_key(PinshuoIc *ic, uint32_t sym, uint32_t raw_states, int is_release);
/* Mouse click on row `row` of the candidate window (index within the page). */
void pinshuo_ic_pick(PinshuoIc *ic, int row);
/* The application reset the input box: if composing, PinyinReset and clear; the session is kept. */
void pinshuo_ic_reset(PinshuoIc *ic);
/* Focus left, or this is no longer the current input method: while composing, PinyinReset first, then CloseSession, clearing the preedit and candidates. The session is reopened on the next input. */
void pinshuo_ic_release(PinshuoIc *ic);

/* ---- Task ---------------------------------------------------------------------------------------------------- */

void pinshuo_task_run(PinshuoTask *task);
void pinshuo_task_free(PinshuoTask *task);

#ifdef __cplusplus
}
#endif
#endif
