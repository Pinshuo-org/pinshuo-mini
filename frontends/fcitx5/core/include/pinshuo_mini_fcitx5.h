/* 拼说mini 的 fcitx5 前端核心(libpinshuo_mini_fcitx5_core.so,Rust cdylib)的 C ABI。手写,与 src/lib.rs 里的 #[no_mangle] 一一对应。
 *
 * 分工:这个库管全部逻辑(Gateway 地址和连接、拼音状态机、修饰键判断、线程和超时);C++ 壳(../src)只把 fcitx5 的对象翻成
 * 下面的调用和回调:按键进来、预编辑和候选窗画出去、上屏、定时器、回到主线程。
 *
 * 线程:除 PinshuoHost.poster_post 和 poster_free 外,所有调用和回调都在 fcitx5 的主线程上。
 * panic 不会越过 ABI:每个入口都用 catch_unwind 兜住,出错时返回 0 / NULL 并往 stderr 写一行(只有函数名)。
 *
 * 字符串都是 NUL 结尾的 UTF-8,只在调用期间有效(接收方要保留就自己复制)。
 * 日志、报错里没有拼音、预编辑、候选和上屏文字。
 */
#ifndef PINSHUO_MINI_FCITX5_H
#define PINSHUO_MINI_FCITX5_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct PinshuoMini PinshuoMini; /* 一个插件:到 Gateway 的连接加壳的回调表 */
typedef struct PinshuoIc PinshuoIc;     /* 一个输入上下文里的拼音 */
typedef struct PinshuoTask PinshuoTask; /* 要在主线程上运行的任务:壳拿到后恰好调一次 pinshuo_task_free;运行(pinshuo_task_run)可有可无,最多一次 */

/* 要画的预编辑和候选窗。show 为 0 时清空(其余字段忽略);用户看到的预编辑带下划线。 */
typedef struct PinshuoView {
    int show;
    const char *preedit;
    int cursor; /* 预编辑里的字节偏移;-1 表示不设置光标 */
    uint32_t n_candidates;
    const char *const *candidates; /* 当前页,n_candidates 项 */
    int highlight;                 /* 高亮行,已限制在 [0, n_candidates) 内 */
    int n_labels;                  /* 选择键标签 1..n_labels */
} PinshuoView;

/* 壳实现的回调。ic 是壳在创建上下文时给的 ic_user(壳里的每输入上下文对象)。 */
typedef struct PinshuoHost {
    void (*render)(void *ic, const PinshuoView *view);
    void (*commit)(void *ic, const char *text);
    /* 一次性定时器:delay_us 微秒后在主线程运行 task(壳拿到 task 的所有权,见 PinshuoTask)。返回句柄;核心用 cancel_timer 销毁(触发过也要)。
     * 精度必须是 1 微秒:fcitx5 的 addTimeEvent 精度参数给 0 时,80 毫秒的定时器实测在约 200 毫秒才触发。 */
    void *(*start_timer)(void *ic, uint64_t delay_us, PinshuoTask *task);
    void (*cancel_timer)(void *timer);
    /* 主线程上创建一个"回到这个输入上下文的主线程"的投递器(持有输入上下文的弱引用)。 */
    void *(*poster_new)(void *ic);
    /* 任意线程:把 task 交到主线程。输入上下文已销毁或调度器已拆除时壳不运行、只释放 task。 */
    void (*poster_post)(void *poster, PinshuoTask *task);
    void (*poster_free)(void *poster);
    /* level:0 信息,1 警告,2 错误。内容只有方法名、状态码、错误码,没有拼音、候选和上屏文字。 */
    void (*log)(int level, const char *msg);
} PinshuoHost;

/* ---- 插件 ---------------------------------------------------------------------------------------------------- */

/* 解析 Gateway 地址(环境变量 PINSHUO_MINI_GATEWAY,再配置文件 $XDG_CONFIG_HOME/pinshuo-mini/frontend.toml,再
 * unix:$XDG_RUNTIME_DIR/pinshuo-mini/gateway.sock),建立(惰性的)连接,登记壳的回调表(内容被复制)。
 * 地址缺失或无效时返回 NULL,原因写进 err(NUL 结尾,截断);不用别的地址凑合。Gateway 没起来不影响返回。 */
PinshuoMini *pinshuo_mini_new(const PinshuoHost *host, char *err, size_t err_len);
/* 向 Gateway 查一次能力(受调用截止时间限制),结果写进 out:成功返回 1("pinyin=available" 或 "pinyin=unavailable ..."),
 * 失败返回 0(一句说明)。 */
int pinshuo_mini_capabilities(PinshuoMini *mini, char *out, size_t out_len);
/* 关闭:之后核心不再调用壳的任何回调(包括 poster_post 和 poster_free),并等正在进行的投递全部返回。
 * 壳必须在拆除调度器和卸载壳库之前调用,且这之前要先销毁所有输入上下文里的 PinshuoIc。 */
void pinshuo_mini_close(PinshuoMini *mini);
void pinshuo_mini_free(PinshuoMini *mini);

/* ---- 拼音 ---------------------------------------------------------------------------------------------------- */

/* ic_user:回调的第一个参数。 */
PinshuoIc *pinshuo_ic_new(PinshuoMini *mini, void *ic_user);
/* 销毁:组合还在就先 PinyinReset,再关闭会话。 */
void pinshuo_ic_free(PinshuoIc *ic);
/* 一个按键。sym 是键符号,raw_states 是原始修饰键位(与 fcitx5 的 KeyState 相同:Shift 1、Ctrl 4、Alt 8、Super 64 等;
 * 带 Shift、Ctrl、Alt、Super、Hyper、Meta 的键交还应用,CapsLock 和 NumLock 不算)。
 * 返回 1:键已处理(壳要 filterAndAccept);0:交还应用。抬起事件返回 0。 */
int pinshuo_ic_key(PinshuoIc *ic, uint32_t sym, uint32_t raw_states, int is_release);
/* 鼠标点中候选窗的第 row 行(页内下标)。 */
void pinshuo_ic_pick(PinshuoIc *ic, int row);
/* 应用重置了输入框:组合中就 PinyinReset 并清空,会话保留。 */
void pinshuo_ic_reset(PinshuoIc *ic);
/* 焦点离开或不再是当前输入法:组合中先 PinyinReset,再 CloseSession,清空预编辑和候选。下一次输入时重新打开会话。 */
void pinshuo_ic_release(PinshuoIc *ic);

/* ---- 任务 ---------------------------------------------------------------------------------------------------- */

void pinshuo_task_run(PinshuoTask *task);
void pinshuo_task_free(PinshuoTask *task);

#ifdef __cplusplus
}
#endif
#endif
