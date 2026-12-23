// JNI shim: com.kokannadian.lillith.LocalLlm -> llama.cpp (on device).
//
// HARD RULE: fully local. This library only opens the GGUF file it is given
// (picked by the user, or downloaded and SHA-256-checked by ModelDownload
// before chat ever sees it); it has no network code, no downloads and no
// telemetry, and chat text never leaves the process. build-apk.sh fails the
// build if the .so imports any socket function.
//
// The prompt is rendered in Java (ChatTemplate: the GGUF's own ChatML or
// Llama 3 format) and streamed back token by token as UTF-8 bytes (JNI's
// NewStringUTF can't carry 4-byte UTF-8 such as emoji). nStop() aborts the
// prompt pass or the reply from any thread.
#include <jni.h>
#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>
#include <stdatomic.h>
#include <stdbool.h>
#include <string.h>
#include <android/log.h>

#include "llama.h"
#include "ggml.h"

#define TAG "LillithLLM"
#define LOGI(...) __android_log_print(ANDROID_LOG_INFO, TAG, __VA_ARGS__)
#define LOGE(...) __android_log_print(ANDROID_LOG_ERROR, TAG, __VA_ARGS__)

typedef struct {
    struct llama_model *model;
    struct llama_context *ctx;
    int n_batch;
    atomic_int stop;
} Llm;

// ggml checks this during every graph compute: Stop also cuts a long prompt pass.
static bool abort_cb(void *ud) {
    return atomic_load(&((Llm *)ud)->stop) != 0;
}

static void quiet_log(enum ggml_log_level level, const char *text, void *ud) {
    (void)ud;
    if (level >= GGML_LOG_LEVEL_WARN) __android_log_print(ANDROID_LOG_WARN, TAG, "%s", text);
}

// ---- GGUF preflight -------------------------------------------------------
// Walks the GGUF header (magic, version, every key/value, every tensor info)
// with bounds checks against the real file size, so a truncated or corrupt
// file gets a clear message here instead of aborting inside llama.cpp.
typedef struct {
    FILE *f;
    uint64_t size, pos;
    char err[160];
} Rd;

static bool rd(Rd *r, void *dst, uint64_t n) {
    if (r->err[0]) return false;
    if (n > r->size - r->pos || r->pos > r->size) {
        snprintf(r->err, sizeof r->err, "the file ends early (truncated download?) at byte %" PRIu64, r->pos);
        return false;
    }
    if (n && fread(dst, 1, (size_t)n, r->f) != n) {
        snprintf(r->err, sizeof r->err, "read error at byte %" PRIu64, r->pos);
        return false;
    }
    r->pos += n;
    return true;
}

static bool skip(Rd *r, uint64_t n) {
    if (r->err[0]) return false;
    if (n > r->size - r->pos) {
        snprintf(r->err, sizeof r->err, "the file ends early (truncated download?) at byte %" PRIu64, r->pos);
        return false;
    }
    if (fseeko(r->f, (off_t)(r->pos + n), SEEK_SET) != 0) {
        snprintf(r->err, sizeof r->err, "seek error at byte %" PRIu64, r->pos);
        return false;
    }
    r->pos += n;
    return true;
}

static bool rd_u32(Rd *r, uint32_t *v) { return rd(r, v, 4); }
static bool rd_u64(Rd *r, uint64_t *v) { return rd(r, v, 8); }

// string: u64 length + bytes. Keeps up to cap-1 bytes in out (if given).
static bool rd_str(Rd *r, char *out, size_t cap) {
    uint64_t n;
    if (!rd_u64(r, &n)) return false;
    if (n > (64u << 20)) {
        snprintf(r->err, sizeof r->err, "a header string is impossibly long (%" PRIu64 " bytes)", n);
        return false;
    }
    if (out && cap) {
        uint64_t keep = n < cap - 1 ? n : cap - 1;
        if (!rd(r, out, keep)) return false;
        out[keep] = 0;
        return skip(r, n - keep);
    }
    return skip(r, n);
}

static int scalar_size(uint32_t t) {
    switch (t) {
        case 0: case 1: case 7: return 1;   // u8 i8 bool
        case 2: case 3: return 2;           // u16 i16
        case 4: case 5: case 6: return 4;   // u32 i32 f32
        case 10: case 11: case 12: return 8; // u64 i64 f64
        default: return 0;
    }
}

static bool skip_value(Rd *r, uint32_t t, uint32_t *u32_out) {
    if (t == 8) return rd_str(r, NULL, 0);
    if (t == 9) {
        uint32_t et;
        uint64_t n;
        if (!rd_u32(r, &et) || !rd_u64(r, &n)) return false;
        if (et == 9) {
            snprintf(r->err, sizeof r->err, "nested arrays in the header");
            return false;
        }
        if (n > (1ull << 28)) {
            snprintf(r->err, sizeof r->err, "a header array is impossibly long");
            return false;
        }
        if (et == 8) {
            for (uint64_t i = 0; i < n; i++)
                if (!rd_str(r, NULL, 0)) return false;
            return true;
        }
        int es = scalar_size(et);
        if (!es) {
            snprintf(r->err, sizeof r->err, "unknown header array type %u", et);
            return false;
        }
        return skip(r, n * (uint64_t)es);
    }
    int sz = scalar_size(t);
    if (!sz) {
        snprintf(r->err, sizeof r->err, "unknown header value type %u", t);
        return false;
    }
    if (u32_out && t == 4) return rd_u32(r, u32_out);
    return skip(r, (uint64_t)sz);
}

// NULL when the file looks like a loadable GGUF; otherwise a short reason.
static const char *gguf_preflight(const char *path, char *buf, size_t cap) {
    Rd r = {0};
    r.f = fopen(path, "rb");
    if (!r.f) {
        snprintf(buf, cap, "can't open the file");
        return buf;
    }
    if (fseeko(r.f, 0, SEEK_END) == 0) r.size = (uint64_t)ftello(r.f);
    fseeko(r.f, 0, SEEK_SET);
    char magic[4];
    uint32_t version = 0;
    uint64_t n_tensors = 0, n_kv = 0;
    uint32_t alignment = 32;
    if (!rd(&r, magic, 4)) goto out;
    if (memcmp(magic, "GGUF", 4) != 0) {
        snprintf(r.err, sizeof r.err, "not a GGUF file (bad magic)");
        goto out;
    }
    if (!rd_u32(&r, &version)) goto out;
    if (version != 2 && version != 3) {
        snprintf(r.err, sizeof r.err, "unsupported GGUF version %u (need 2 or 3)", version);
        goto out;
    }
    if (!rd_u64(&r, &n_tensors) || !rd_u64(&r, &n_kv)) goto out;
    if (n_tensors == 0 || n_tensors > 100000 || n_kv > 100000) {
        snprintf(r.err, sizeof r.err, "implausible header (%" PRIu64 " tensors, %" PRIu64 " keys)", n_tensors, n_kv);
        goto out;
    }
    for (uint64_t i = 0; i < n_kv; i++) {
        char key[96];
        uint32_t t;
        if (!rd_str(&r, key, sizeof key) || !rd_u32(&r, &t)) goto out;
        uint32_t v = 0;
        bool is_align = strcmp(key, "general.alignment") == 0;
        if (!skip_value(&r, t, is_align ? &v : NULL)) goto out;
        if (is_align && t == 4) {
            if (v == 0 || (v & (v - 1)) != 0 || v > 65536) {
                snprintf(r.err, sizeof r.err, "bad general.alignment %u", v);
                goto out;
            }
            alignment = v;
        }
    }
    // tensor infos: remember each (offset, byte size); check after we know where data starts
    uint64_t max_end = 0;
    for (uint64_t i = 0; i < n_tensors; i++) {
        uint32_t nd, type;
        uint64_t ne[4] = {1, 1, 1, 1}, off;
        if (!rd_str(&r, NULL, 0) || !rd_u32(&r, &nd)) goto out;
        if (nd == 0 || nd > 4) {
            snprintf(r.err, sizeof r.err, "tensor %" PRIu64 " has %u dimensions", i, nd);
            goto out;
        }
        for (uint32_t d = 0; d < nd; d++)
            if (!rd_u64(&r, &ne[d])) goto out;
        if (!rd_u32(&r, &type) || !rd_u64(&r, &off)) goto out;
        if (type >= GGML_TYPE_COUNT || ggml_type_size((enum ggml_type)type) == 0 ||
            ggml_blck_size((enum ggml_type)type) <= 0) {
            snprintf(r.err, sizeof r.err, "tensor %" PRIu64 " has unknown type %u", i, type);
            goto out;
        }
        int64_t blk = ggml_blck_size((enum ggml_type)type);
        if (ne[0] % (uint64_t)blk != 0 || off % alignment != 0) {
            snprintf(r.err, sizeof r.err, "tensor %" PRIu64 " is misaligned", i);
            goto out;
        }
        uint64_t bytes, tmp;
        if (__builtin_mul_overflow(ne[0] / (uint64_t)blk, (uint64_t)ggml_type_size((enum ggml_type)type), &bytes) ||
            __builtin_mul_overflow(bytes, ne[1], &tmp) || __builtin_mul_overflow(tmp, ne[2], &bytes) ||
            __builtin_mul_overflow(bytes, ne[3], &tmp) || __builtin_add_overflow(off, tmp, &bytes)) {
            snprintf(r.err, sizeof r.err, "tensor %" PRIu64 " size overflows", i);
            goto out;
        }
        if (bytes > max_end) max_end = bytes;
    }
    {
        uint64_t data = (r.pos + alignment - 1) / alignment * alignment;
        if (data > r.size || max_end > r.size - data) {
            snprintf(r.err, sizeof r.err,
                     "the file is incomplete: tensors need %" PRIu64 " bytes, the file has %" PRIu64,
                     data + max_end, r.size);
        }
    }
out:
    fclose(r.f);
    if (!r.err[0]) return NULL;
    snprintf(buf, cap, "%s", r.err);
    return buf;
}

// null if `path` is a loadable GGUF, else why not (shown to the user).
JNIEXPORT jstring JNICALL
Java_com_kokannadian_lillith_LocalLlm_nCheck(JNIEnv *env, jclass cls, jstring jpath) {
    (void)cls;
    if (!jpath) return (*env)->NewStringUTF(env, "no file");
    const char *path = (*env)->GetStringUTFChars(env, jpath, NULL);
    if (!path) return (*env)->NewStringUTF(env, "out of memory");
    char buf[192];
    const char *err = gguf_preflight(path, buf, sizeof buf);
    (*env)->ReleaseStringUTFChars(env, jpath, path);
    return err ? (*env)->NewStringUTF(env, err) : NULL;
}

JNIEXPORT jlong JNICALL
Java_com_kokannadian_lillith_LocalLlm_nLoad(JNIEnv *env, jclass cls, jstring jpath, jint n_ctx,
                                            jint n_threads) {
    (void)cls;
    static int inited = 0;
    if (!inited) {
        llama_log_set(quiet_log, NULL);
        llama_backend_init();
        inited = 1;
    }
    if (!jpath) return 0;
    const char *path = (*env)->GetStringUTFChars(env, jpath, NULL);
    if (!path) return 0;
    char why[192];
    if (gguf_preflight(path, why, sizeof why)) {
        LOGE("refusing to load: %s", why);
        (*env)->ReleaseStringUTFChars(env, jpath, path);
        return 0;
    }
    struct llama_model_params mp = llama_model_default_params();
    mp.n_gpu_layers = 0;
    struct llama_model *model = llama_model_load_from_file(path, mp);
    (*env)->ReleaseStringUTFChars(env, jpath, path);
    if (!model) {
        LOGE("model load failed");
        return 0;
    }
    struct llama_context_params cp = llama_context_default_params();
    cp.n_ctx = n_ctx > 0 ? (uint32_t)n_ctx : 2048;
    cp.n_batch = 512;
    cp.n_threads = n_threads > 0 ? n_threads : 4;
    cp.n_threads_batch = cp.n_threads;
    struct llama_context *ctx = llama_init_from_model(model, cp);
    if (!ctx) {
        LOGE("context init failed");
        llama_model_free(model);
        return 0;
    }
    Llm *l = calloc(1, sizeof(Llm));
    if (!l) {
        llama_free(ctx);
        llama_model_free(model);
        return 0;
    }
    l->model = model;
    l->ctx = ctx;
    l->n_batch = 512;
    atomic_init(&l->stop, 0);
    llama_set_abort_callback(ctx, abort_cb, l);
    LOGI("model loaded (n_ctx=%u)", llama_n_ctx(ctx));
    return (jlong)(intptr_t)l;
}

JNIEXPORT void JNICALL
Java_com_kokannadian_lillith_LocalLlm_nFree(JNIEnv *env, jclass cls, jlong h) {
    (void)env;
    (void)cls;
    Llm *l = (Llm *)(intptr_t)h;
    if (!l) return;
    llama_free(l->ctx);
    llama_model_free(l->model);
    free(l);
}

// The GGUF's own chat template (tokenizer.chat_template), or NULL.
JNIEXPORT jbyteArray JNICALL
Java_com_kokannadian_lillith_LocalLlm_nTemplate(JNIEnv *env, jclass cls, jlong h) {
    (void)cls;
    Llm *l = (Llm *)(intptr_t)h;
    if (!l) return NULL;
    const char *t = llama_model_chat_template(l->model, NULL);
    if (!t) return NULL;
    jsize n = (jsize)strlen(t);
    jbyteArray arr = (*env)->NewByteArray(env, n);
    if (arr) (*env)->SetByteArrayRegion(env, arr, 0, n, (const jbyte *)t);
    return arr;
}

// Any thread: stop the reply in progress (prompt pass or generation).
JNIEXPORT void JNICALL
Java_com_kokannadian_lillith_LocalLlm_nStop(JNIEnv *env, jclass cls, jlong h) {
    (void)env;
    (void)cls;
    Llm *l = (Llm *)(intptr_t)h;
    if (l) atomic_store(&l->stop, 1);
}

static llama_token *tokenize(const struct llama_vocab *vocab, const char *text, int32_t len, int32_t *n) {
    int32_t need = -llama_tokenize(vocab, text, len, NULL, 0, true, true);
    if (need <= 0) {
        *n = 0;
        return NULL;
    }
    llama_token *toks = malloc(sizeof(llama_token) * (size_t)need);
    if (!toks) {
        *n = -1;
        return NULL;
    }
    *n = llama_tokenize(vocab, text, len, toks, need, true, true);
    return toks;
}

// prompt: the whole chat, rendered, ending with the assistant header.
// system_prefix: the rendered system turn alone (persona + hard limit), kept
// whole when the chat must be cut to fit the context. Each piece of the reply
// is passed to sink.onToken(byte[]); it returns false to stop.
// Returns 0 (done or stopped), 1 (prompt doesn't fit), 2 (decode failed / out
// of memory), 3 (bad arguments).
JNIEXPORT jint JNICALL
Java_com_kokannadian_lillith_LocalLlm_nChat(JNIEnv *env, jclass cls, jlong h, jbyteArray jprompt,
                                            jbyteArray jsys, jint max_tokens, jfloat temp, jfloat top_p,
                                            jint top_k, jfloat repeat_penalty, jint seed, jobject sink) {
    (void)cls;
    Llm *l = (Llm *)(intptr_t)h;
    if (!l || !jprompt || !sink) return 3;
    atomic_store(&l->stop, 0);
    jclass sc = (*env)->GetObjectClass(env, sink);
    jmethodID on_token = (*env)->GetMethodID(env, sc, "onToken", "([B)Z");
    if (!on_token) return 3;
    const struct llama_vocab *vocab = llama_model_get_vocab(l->model);

    jsize plen = (*env)->GetArrayLength(env, jprompt);
    char *prompt = malloc((size_t)plen + 1);
    if (!prompt) return 2;
    (*env)->GetByteArrayRegion(env, jprompt, 0, plen, (jbyte *)prompt);
    prompt[plen] = 0;
    int32_t n_tok = 0;
    llama_token *toks = tokenize(vocab, prompt, plen, &n_tok);
    free(prompt);
    if (n_tok < 0 || !toks) {
        free(toks);
        return n_tok < 0 ? 2 : 3;
    }
    int32_t sys_tok = 0;
    if (jsys) {
        jsize slen = (*env)->GetArrayLength(env, jsys);
        char *sys = malloc((size_t)slen + 1);
        if (sys) {
            (*env)->GetByteArrayRegion(env, jsys, 0, slen, (jbyte *)sys);
            sys[slen] = 0;
            sys_tok = -llama_tokenize(vocab, sys, slen, NULL, 0, true, true);
            if (sys_tok < 0) sys_tok = 0;
            free(sys);
        }
    }
    int32_t n_ctx = (int32_t)llama_n_ctx(l->ctx);
    if (max_tokens <= 0) max_tokens = 160;
    if (n_tok + max_tokens >= n_ctx) {
        // Too long: keep the system turn (her persona and its hard limit) and
        // the newest tail of the chat, dropping the oldest turns in between.
        int32_t keep = n_ctx - max_tokens - 8;
        if (sys_tok >= n_tok || sys_tok > keep - 64) sys_tok = 0;
        if (keep <= 16 || sys_tok == 0) {
            free(toks);
            LOGE("prompt does not fit (%d tokens, system %d, n_ctx %d)", n_tok, sys_tok, n_ctx);
            return 1;
        }
        int32_t tail = keep - sys_tok;
        memmove(toks + sys_tok, toks + (n_tok - tail), sizeof(llama_token) * (size_t)tail);
        n_tok = keep;
        LOGI("prompt cut to %d tokens: system turn (%d) kept, oldest turns dropped", n_tok, sys_tok);
    }

    llama_memory_clear(llama_get_memory(l->ctx), true);
    for (int32_t i = 0; i < n_tok; i += l->n_batch) {
        int32_t cnt = n_tok - i < l->n_batch ? n_tok - i : l->n_batch;
        int32_t rc = llama_decode(l->ctx, llama_batch_get_one(toks + i, cnt));
        if (rc != 0) {
            free(toks);
            if (atomic_load(&l->stop)) return 0; // aborted by Stop
            LOGE("decode failed (%d)", rc);
            return 2;
        }
    }
    free(toks);

    struct llama_sampler *smpl = llama_sampler_chain_init(llama_sampler_chain_default_params());
    // The active model file's sampling (defaults = the desktop Modelfile,
    // lillith-setup LILY_*): repeat penalty over 256 tokens, top_k, top_p,
    // min_p 0.1, temperature.
    llama_sampler_chain_add(smpl, llama_sampler_init_penalties(llama_vocab_n_tokens(vocab), 256,
                                                               repeat_penalty >= 1.0f ? repeat_penalty : 1.1f,
                                                               0.0f, 0.0f));
    if (top_k > 0) llama_sampler_chain_add(smpl, llama_sampler_init_top_k(top_k));
    llama_sampler_chain_add(smpl, llama_sampler_init_top_p(top_p > 0 ? top_p : 0.95f, 1));
    llama_sampler_chain_add(smpl, llama_sampler_init_min_p(0.1f, 1));
    llama_sampler_chain_add(smpl, llama_sampler_init_temp(temp > 0 ? temp : 0.95f));
    llama_sampler_chain_add(smpl, llama_sampler_init_dist((uint32_t)seed));

    jint result = 0;
    for (int i = 0; i < max_tokens && !atomic_load(&l->stop); i++) {
        llama_token t = llama_sampler_sample(smpl, l->ctx, -1);
        if (llama_vocab_is_eog(vocab, t)) break;
        char piece[256];
        int32_t pn = llama_token_to_piece(vocab, t, piece, sizeof(piece), 0, false);
        if (pn > 0) {
            jbyteArray arr = (*env)->NewByteArray(env, pn);
            if (!arr) {
                result = 2;
                break;
            }
            (*env)->SetByteArrayRegion(env, arr, 0, pn, (const jbyte *)piece);
            jboolean more = (*env)->CallBooleanMethod(env, sink, on_token, arr);
            (*env)->DeleteLocalRef(env, arr);
            if ((*env)->ExceptionCheck(env) || !more) break;
        }
        llama_token one = t;
        if (llama_decode(l->ctx, llama_batch_get_one(&one, 1)) != 0) break;
    }
    llama_sampler_free(smpl);
    return result;
}
