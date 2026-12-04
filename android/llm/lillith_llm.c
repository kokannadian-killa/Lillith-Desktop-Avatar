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
#include <stdlib.h>
#include <stdatomic.h>
#include <stdbool.h>
#include <string.h>
#include <android/log.h>

#include "llama.h"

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
    const char *path = (*env)->GetStringUTFChars(env, jpath, NULL);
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
                                            jint seed, jobject sink) {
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
    // Same sampling as the desktop Modelfile (lillith-setup LILY_*): repeat
    // penalty 1.1 over 256 tokens, top_p 0.95, min_p 0.1, temperature 0.95.
    llama_sampler_chain_add(smpl, llama_sampler_init_penalties(llama_vocab_n_tokens(vocab), 256, 1.1f, 0.0f, 0.0f));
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
