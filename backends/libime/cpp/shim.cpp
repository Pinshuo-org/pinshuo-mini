// Pinshuo libime backend's C++ shim. libime only has a C++ interface; this wraps the few operations Pinshuo needs as C functions, and Rust calls them through FFI.
// No function lets a C++ exception cross the boundary: on error it returns a null pointer or false. Strings are written to a buffer supplied by the caller, and the number of bytes needed (excluding the trailing 0) is returned;
// when the buffer is too small, only the part that fits is written, and the caller retries based on the return value.
// Privacy: nothing is logged here; pre-edit, candidate and committed text never leave the buffer supplied by the caller.
// License: links libime (LGPL-2.1-or-later), dynamically.

#include <libime/core/userlanguagemodel.h>
#include <libime/pinyin/pinyincontext.h>
#include <libime/pinyin/pinyindictionary.h>
#include <libime/pinyin/pinyinime.h>

#include <cstddef>
#include <cstring>
#include <exception>
#include <memory>
#include <string>
#include <utility>

using libime::PinyinContext;
using libime::PinyinDictFormat;
using libime::PinyinDictionary;
using libime::PinyinIME;
using libime::PinyinPreeditMode;
using libime::UserLanguageModel;

namespace {

size_t put(const std::string &s, char *buf, size_t cap) {
    if (buf != nullptr && cap > 0) {
        const size_t n = s.size() < cap ? s.size() : cap;
        std::memcpy(buf, s.data(), n);
    }
    return s.size();
}

} // namespace

extern "C" {

// Loads the system dictionary and language model, and creates the shared PinyinIME. Returns a null pointer on failure.
void *pshm_ime_new(const char *dict_path, const char *lm_path) {
    try {
        auto dict = std::make_unique<PinyinDictionary>();
        dict->load(PinyinDictionary::SystemDict, dict_path, PinyinDictFormat::Binary);
        auto model = std::make_unique<UserLanguageModel>(lm_path);
        auto *ime = new PinyinIME(std::move(dict), std::move(model));
        // The pre-edit uses the "pinyin segmentation" form (ni hao); the protocol layer replaces the spaces with apostrophes.
        ime->setPreeditMode(PinyinPreeditMode::Pinyin);
        return ime;
    } catch (...) {
        return nullptr;
    }
}

void pshm_ime_free(void *ime) { delete static_cast<PinyinIME *>(ime); }

void *pshm_ctx_new(void *ime) {
    try {
        return new PinyinContext(static_cast<PinyinIME *>(ime));
    } catch (...) {
        return nullptr;
    }
}

void pshm_ctx_free(void *ctx) { delete static_cast<PinyinContext *>(ctx); }

// Feeds a run of lowercase letters. Returns whether they were accepted.
bool pshm_ctx_type(void *ctx, const char *s, size_t len) {
    try {
        return static_cast<PinyinContext *>(ctx)->type(s, len);
    } catch (...) {
        return false;
    }
}

// Backspace: deletes the character before the cursor; a partial selection is undone first (libime's cancelTill). Returns whether anything changed.
bool pshm_ctx_backspace(void *ctx) {
    try {
        auto *c = static_cast<PinyinContext *>(ctx);
        if (c->empty()) {
            return false;
        }
        if (c->selected() || c->selectedLength() > 0) {
            // Undo the most recent selection.
            c->cancel();
            return true;
        }
        c->backspace();
        return true;
    } catch (...) {
        return false;
    }
}

void pshm_ctx_clear(void *ctx) {
    try {
        static_cast<PinyinContext *>(ctx)->clear();
    } catch (...) {
    }
}

bool pshm_ctx_empty(void *ctx) { return static_cast<PinyinContext *>(ctx)->empty(); }

// Pre-edit (selected text plus remaining pinyin, with pinyin split into syllables by spaces). The cursor is a UTF-8 byte offset.
size_t pshm_ctx_preedit(void *ctx, char *buf, size_t cap, size_t *cursor) {
    try {
        auto [text, pos] = static_cast<PinyinContext *>(ctx)->preeditWithCursor();
        if (cursor != nullptr) {
            *cursor = pos;
        }
        return put(text, buf, cap);
    } catch (...) {
        return 0;
    }
}

// Number of bytes of selected text at the start of the pre-edit.
size_t pshm_ctx_selected_len(void *ctx) {
    try {
        return static_cast<PinyinContext *>(ctx)->selectedSentence().size();
    } catch (...) {
        return 0;
    }
}

size_t pshm_ctx_candidate_count(void *ctx) {
    try {
        return static_cast<PinyinContext *>(ctx)->candidates().size();
    } catch (...) {
        return 0;
    }
}

size_t pshm_ctx_candidate(void *ctx, size_t index, char *buf, size_t cap) {
    try {
        const auto &list = static_cast<PinyinContext *>(ctx)->candidates();
        if (index >= list.size()) {
            return 0;
        }
        return put(list[index].toString(), buf, cap);
    } catch (...) {
        return 0;
    }
}

// Selects candidate index. When a whole segment is selected, writes all the selected text to commit (returns the number of bytes needed), then learns and clears;
// when not fully selected, returns 0 and the selected part stays in the context. An invalid index returns SIZE_MAX.
size_t pshm_ctx_select(void *ctx, size_t index, char *commit, size_t cap) {
    try {
        auto *c = static_cast<PinyinContext *>(ctx);
        if (index >= c->candidates().size()) {
            return static_cast<size_t>(-1);
        }
        c->select(index);
        if (!c->selected()) {
            return 0;
        }
        const std::string text = c->selectedSentence();
        c->learn();
        c->clear();
        return put(text, commit, cap);
    } catch (...) {
        return static_cast<size_t>(-1);
    }
}

} // extern "C"
