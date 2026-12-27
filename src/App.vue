<script setup lang="ts">
import { ref, computed, onMounted, watch } from "vue";
import {
  Smartphone,
  ScrollText,
  Play,
  Square,
  Settings,
  Minus,
  X,
  List,
  CircleCheck,
  ScanLine,
  Clock3,
  Sparkles,
} from "@lucide/vue";
const invoke = (window as any).__TAURI__.core.invoke;
const win = (action: string) => invoke("window_action", { action });
const modal = ref(""),
  id = ref(""),
  model = ref(""),
  frame = ref<any>(),
  templates = ref(0);
const pkg = "com.luna.music";
const running = ref(false),
  busy = ref(false),
  status = ref("正在连接"),
  key = ref(""),
  saved = ref(false),
  candidate = ref(false),
  marked = ref(false);
const ai = ref(false),
  learn = ref(false),
  limit = ref(0),
  cap = ref(5),
  calls = ref(0),
  clicks = ref(0),
  seconds = ref(0);
const duration = computed(() =>
  [
    Math.floor(seconds.value / 3600),
    Math.floor(seconds.value / 60) % 60,
    seconds.value % 60,
  ]
    .map((n) => String(n).padStart(2, "0"))
    .join(":"),
);
const logs = ref<{ time: string; msg: string; detail: string }[]>([]);
const actions: Record<string, string> = {
  reward: "领取奖励",
  close: "关闭广告",
  home: "免费听入口",
  live_exit: "直播间退出按钮",
};
let started = 0,
  homeAttempts = 0,
  epoch = 0,
  code = "",
  next = 0,
  miss = 0,
  fails = 0,
  timer: any,
  waiting = 0,
  checking = false;
const settingsKey = "abbot.preferences";
const valid = (n: unknown, max = 999999) =>
  Number.isInteger(n) && Number(n) >= 0 && Number(n) <= max;
const ready = computed(() => valid(limit.value) && valid(cap.value, 30));
function loadSettings() {
  try {
    const s = JSON.parse(localStorage.getItem(settingsKey) || "{}");
    if (valid(s.limit)) limit.value = s.limit;
    if (valid(s.cap, 30)) cap.value = s.cap;
    ai.value = saved.value && s.ai === true;
    learn.value = s.learn === true;
  } catch {
    log("无法读取设置，已使用默认值");
  }
}
watch([ai, learn, limit, cap], () => {
  if (!ready.value) return;
  try {
    localStorage.setItem(
      settingsKey,
      JSON.stringify({
        ai: ai.value,
        learn: learn.value,
        limit: limit.value,
        cap: cap.value,
      }),
    );
  } catch {
    log("设置未保存");
  }
});
const hit = computed(() => frame.value?.hit);
let review = false;
let unconfirmed = 0;
const area = computed(() => {
  let { w, h } = frame.value,
    [x, y, a, b] = hit.value.rect;
  return {
    left: (x / w) * 100 + "%",
    top: (y / h) * 100 + "%",
    width: (a / w) * 100 + "%",
    height: (b / h) * 100 + "%",
  };
});

function log(msg: string, detail = "") {
  logs.value.unshift({
    time: new Date().toLocaleTimeString("zh-CN", { hour12: false }),
    msg,
    detail,
  });
  if (logs.value.length > 200) logs.value.pop();
}
const run = (op: string, cloud = false, name = "") =>
  invoke("run", { op, id: id.value, pkg, cloud, name, epoch });
async function library(clear = false) {
  if (!id.value) return;
  try {
    templates.value = await run(clear ? "clear" : "library");
    if (clear) modal.value = "设置";
  } catch (e) {
    log("无法读取学习记录", String(e));
  }
}
let transport = "",
  failures = 0,
  retryAt = 0;
const token = (row: string) => row.match(/transport_id:(\S+)/)?.[1] ?? "";
async function poll() {
  if (checking || busy.value) return;
  if (running.value) {
    checking = true;
    const session = epoch;
    try {
      const rows: string[] = await run("connection");
      if (session !== epoch || !running.value) return;
      if (
        !rows.some((r) => {
          const [serial, state] = r.split(/\s+/);
          return (
            serial === id.value && state === "device" && token(r) === transport
          );
        })
      ) {
        frame.value = null;
        await stop("手机连接中断或已重新连接，请检查 USB 数据线和调试授权");
      }
    } catch {
      if (session === epoch && running.value) {
        frame.value = null;
        await stop("ADB 连接异常，请检查手机连接");
      }
    } finally {
      checking = false;
    }
    return;
  }
  if (Date.now() < retryAt) return;
  checking = true;
  const e = epoch;
  const stale = () => running.value || busy.value || epoch !== e;
  try {
    const { rows, hint }: { rows: string[]; hint: string } =
      await run("devices");
    if (stale()) return;
    const devices = rows.filter((row) => row.split(/\s+/)[1] === "device");
    const row =
      devices.find((row) => row.split(/\s+/)[0] === id.value) || devices[0];
    if (!row) {
      const reason = rows.some((r) => r.includes("unauthorized"))
        ? "请在手机上允许 USB 调试"
        : rows.length
          ? "设备离线"
          : hint || "等待连接";
      if (status.value !== reason) log(reason);
      status.value = reason;
      id.value = "";
      model.value = "";
      frame.value = null;
      templates.value = 0;
      return;
    }
    const serial = row.split(/\s+/)[0];
    if (id.value !== serial || token(row) !== transport) {
      transport = token(row);
      id.value = serial;
      model.value = (
        row.match(/model:(\S+)/)?.[1] || "Android 手机"
      ).replaceAll("_", " ");
      frame.value = null;
      templates.value = 0;
      status.value = "正在读取手机画面";
      await library();
    }
    if (stale()) return;
    const preview = await run("preview");
    if (!stale()) {
      if (!frame.value) log("手机已连接", model.value);
      failures = 0;
      frame.value = preview;
      if (status.value !== "任务已暂停") status.value = "已连接";
    }
  } catch (e) {
    if (!stale()) {
      retryAt = Date.now() + 1000 * 2 ** Math.min(++failures, 3);
      const msg = "正在重连 · " + String(e);
      if (status.value !== msg) log(msg);
      status.value = msg;
      frame.value = null;
    }
  } finally {
    checking = false;
  }
}
const feedback = ref("");
const credentialState = ref("正在检查");
async function openSettings() {
  modal.value = "设置";
  if (!running.value) await credential("status");
}
async function credential(op: string) {
  busy.value = true;
  if (op === "status") credentialState.value = "正在检查";
  try {
    saved.value = await invoke("credential", { op, key: key.value.trim() });
    credentialState.value = saved.value ? "已保存 · 未验证可用性" : "未配置";
    if (!saved.value) ai.value = false;
    key.value = "";
    feedback.value =
      op === "save" ? "密钥已保存" : op === "clear" ? "密钥已移除" : "";
  } catch (err) {
    if (op === "status") {
      credentialState.value = "读取失败";
      saved.value = false;
      ai.value = false;
    }
    feedback.value = String(err);
  } finally {
    busy.value = false;
  }
}
function closeModal() {
  if (busy.value) return;
  if (modal.value === "设置" && !ready.value) {
    feedback.value = "请输入有效的整数上限";
    return;
  }
  if (modal.value === "清除学习记录？") {
    modal.value = "设置";
    return;
  }
  key.value = "";
  feedback.value = "";
  modal.value = "";
}
function requestClose() {
  if (running.value) modal.value = "停止任务并退出？";
  else win("close");
}
async function quit() {
  await stop("已停止", false);
  await win("close");
}
function pauseMessage(reason: string) {
  let advice = "请解锁手机，检查任务页面是否正常，确认按钮未被遮挡。";
  if (reason.includes("前台")) {
    advice = "请解锁手机，切回汽水音乐。切换应用后，助手会暂停以避免误点。";
  } else if (/ADB|设备|授权|连接/.test(reason)) {
    advice = "请检查 USB 数据线和手机调试授权，等待设备自动重连。";
  } else if (/竖屏|尺寸/.test(reason)) {
    advice = "请将手机恢复竖屏，再重新开始。";
  } else if (/AI|DeepSeek/.test(reason)) {
    advice =
      "请先核对手机画面。如需云端辅助，请检查「设置」中的连接和请求上限。";
  }
  return [
    reason,
    advice,
    "确认后不会自动点击。处理完毕后，请手动点击「开始任务」。",
  ].join("\n\n");
}
async function stop(reason = "已停止", notify = true) {
  running.value = false;
  marked.value = false;
  if (modal.value === "停止任务并退出？") modal.value = "";
  candidate.value = false;
  clearTimeout(timer);
  status.value = notify ? "任务已暂停" : reason;
  busy.value = true;
  log(reason);
  try {
    if (notify) {
      try {
        const path = await run("save_failure", false, reason);
        if (path) log("故障截图已保存到本机", path);
      } catch (err) {
        log("故障截图保存失败", String(err));
      }
    }
    epoch = await invoke("reset");
  } finally {
    if (notify) {
      const message = pauseMessage(reason);
      try {
        await invoke("pause_alert", { message });
      } catch {
        window.alert("汽水畅行助手 · 任务已暂停\n\n" + message);
      }
    }
    busy.value = false;
  }
}
function schedule(ms = 1600) {
  if (running.value) timer = setTimeout(() => scan(), ms);
}

async function start() {
  if (running.value || busy.value || !id.value || !frame.value || !ready.value)
    return;
  busy.value = true;
  try {
    epoch = await invoke("reset");
    running.value = true;
    started = Date.now();
    seconds.value =
      homeAttempts =
      clicks.value =
      calls.value =
      miss =
      fails =
      waiting =
        0;
    review = false;
    unconfirmed = 0;
    code = "";
    status.value = "正在启动";
    log("正在打开汽水音乐");
    busy.value = false;
    const e = epoch;
    try {
      await run("launch");
    } catch (err) {
      if (e === epoch && running.value) await stop(String(err));
      return;
    }
    if (e !== epoch || !running.value) return;
    log("已连接汽水音乐", pkg);
    status.value = "运行中";
    schedule(600);
  } catch (err) {
    busy.value = false;
    log(String(err));
  }
}
async function scan() {
  if (modal.value === "停止任务并退出？") {
    schedule();
    return;
  }
  let cloud = false;
  let e = epoch;
  try {
    const eligible = ai.value && calls.value < Math.min(cap.value, 30);
    if (review) {
      if (!eligible) return stop("无法复核：AI 未启用或请求次数已用完");
      if (Date.now() < next) {
        status.value = "等待 AI 复核";
        schedule(next - Date.now());
        return;
      }
      status.value = "AI 正在复核";
    }
    cloud = eligible && (review || miss >= 3) && Date.now() >= next;
    const f = await run(review ? "review" : "scan", cloud, code);
    if (e != epoch || !running.value) return;
    frame.value = f;

    fails = 0;
    if (f.wait) {
      const label =
        f.wait === "live"
          ? "等待直播间退出按钮"
          : f.wait === "loading"
            ? "数据加载中"
            : "广告倒计时中";
      if (status.value !== label) log(label);
      status.value = label;
      miss = 0;
      {
        if (++waiting > (f.wait === "live" ? 6 : 55))
          return stop("等待超时，请检查手机");
        schedule();
      }
      return;
    }
    status.value = "运行中";
    if (f.used) {
      next = Date.now() + 30000;
      calls.value++;
      code = f.code;
      log("DeepSeek 已分析当前页面");
    }
    if (!hit.value) {
      if (review) return stop("AI 未找到可安全点击的新目标，已暂停");
      if (miss === 2)
        log(
          eligible
            ? "连续三次未匹配，下一轮可用时请求 AI"
            : "连续三次未匹配，AI 未启用或次数已用完",
        );
      if (++miss >= 25) return stop("持续未识别，已暂停");
      waiting = 0;
      schedule();
      return;
    }
    miss = 0;
    if (f.agreed) log("AI 与本地一致，复查后最后重试一次");
    else if (review && f.used) log("AI 建议有差异，请人工确认");
    review = false;
    log(
      "已识别" + actions[hit.value.action],
      (f.used ? "AI" : "本地") +
        "匹配度 " +
        Math.round(hit.value.score * 100) +
        "%",
    );
    marked.value = true;
    if (hit.value.action === "home" && homeAttempts >= 3)
      return stop("反复返回主页，请检查免费听页面");
    if (f.confirm) {
      candidate.value = true;
      status.value = "等待确认";
      log("请核对图中标记，确认后才会点击");
      return;
    }
    await tap();
  } catch (err) {
    if (e != epoch || !running.value) return;
    log(err);
    if (/前台|竖屏|ADB|连接中断/.test(String(err))) return stop(String(err));
    if (cloud) {
      next = Date.now() + 30000;
      calls.value++;
      if (review) return stop("AI 复核失败，未重复点击");
    }
    if (++fails >= 4) return stop("连续四次识别失败：" + String(err));
    schedule(1000 * 2 ** fails);
  }
}
async function tap() {
  candidate.value = false;
  status.value = "运行中";
  const e = epoch;
  await new Promise((r) => setTimeout(r, 1450));
  if (!running.value || e != epoch) return;
  try {
    if (modal.value === "停止任务并退出？") {
      marked.value = false;
      schedule();
      return;
    }
    const result = await run("tap", ai.value && learn.value);
    if (e != epoch) return;
    marked.value = false;
    if (typeof result === "string") {
      log(result);
      if (++waiting >= 20) return stop("长时间未确认目标");
      schedule();
      return;
    }
    if (result.counted) {
      homeAttempts = 0;
      clicks.value++;
      log("已点击领取奖励", result.message || result.error);
    }
    if (result.error) return stop(result.error);
    if (limit.value && clicks.value >= limit.value) {
      if (result.message === "点击效果未确认") log("点击效果未确认");
      return stop("已达完成次数上限", false);
    }
    if (result.message === "点击效果未确认") {
      log(result.message);
      unconfirmed++;
      if (unconfirmed >= 3) return stop("三次点击效果未确认，已暂停");
      if (unconfirmed === 1) {
        log("等待页面响应，重新识别后再试");
        schedule(2000);
      } else {
        review = true;
        log("连续两次点击未确认，准备 AI 复核");
        schedule(900);
      }
      return;
    }
    unconfirmed = 0;
    waiting = 0;
    const action = hit.value.action;
    if (action === "home") {
      homeAttempts++;
      log(result.message);
      schedule(3200);
      return;
    }
    if (!result.counted)
      log(
        action === "live_exit" ? "已退出直播间" : "已点击关闭按钮",
        result.message,
      );
    await library();
    if (e !== epoch || !running.value) return;
    schedule();
  } catch (err) {
    if (e == epoch && running.value) {
      await stop(String(err));
    }
  }
}

onMounted(async () => {
  window.addEventListener("abbot-close", requestClose);
  window.addEventListener("keydown", (e) => {
    if (e.key === "Escape") closeModal();
    if (
      e.key === "F5" ||
      (e.ctrlKey && ["r", "+", "-", "=", "0"].includes(e.key))
    )
      e.preventDefault();
  });
  window.addEventListener(
    "wheel",
    (e) => {
      if (e.ctrlKey) e.preventDefault();
    },
    { passive: false },
  );
  epoch = await invoke("reset");
  await credential("status");
  loadSettings();
  poll();
  setInterval(() => poll(), 2200);
  setInterval(() => {
    if (running.value)
      seconds.value = Math.floor((Date.now() - started) / 1000);
  }, 500);
});
</script>

<template>
  <main @contextmenu.prevent>
    <div class="shell" :inert="!!modal">
      <header @mousedown.self.left="win('drag')" @dblclick.self="win('max')">
        <img class="logo" src="../Abbot.svg" alt="" /><strong
          >汽水畅行助手</strong
        >
        <button
          id="settings"
          title="设置"
          :disabled="busy"
          @click="openSettings"
        >
          <Settings /></button
        ><i />
        <button title="最小化" @click="win('min')"><Minus /></button>
        <button title="最大化或还原" @click="win('max')"><Square /></button>
        <button title="关闭" @click="requestClose"><X /></button>
      </header>
      <section>
        <article class="preview">
          <div class="between">
            <h2 class="row"><Smartphone />手机预览</h2>
            <small v-if="frame">{{ frame.w }} × {{ frame.h }}</small>
          </div>
          <div class="stage">
            <div
              v-if="frame"
              class="phone"
              :style="{
                aspectRatio: frame.w + '/' + frame.h,
                height: 'min(100cqh, ' + (100 * frame.h) / frame.w + 'cqw)',
              }"
            >
              <img :src="frame.src" alt="当前手机画面" draggable="false" /><i
                v-if="marked && hit"
                :style="area"
              />
            </div>
            <div v-else class="empty">
              <Smartphone />
              <h2>{{ id ? "等待手机画面" : "等待连接手机" }}</h2>
              <p>
                {{ id ? "请解锁手机并保持竖屏" : "连接 USB 数据线并允许调试" }}
              </p>
            </div>
          </div>
        </article>
        <aside>
          <article class="dash">
            <div class="between">
              <div class="row">
                <div class="device"><Smartphone /></div>
                <div>
                  <h3>{{ model || "Android 手机" }}</h3>
                  <small>{{ id ? "USB 连接" : "自动检测设备" }}</small>
                </div>
              </div>
              <div
                class="status"
                :class="{ offline: !id || status === '任务已暂停' }"
              >
                {{ status }}
              </div>
            </div>
            <div class="stats">
              <div
                title="每次成功发送“领取奖励”点击指令计一次，不代表时长到账。"
              >
                已完成次数<b>{{ clicks }}</b>
              </div>
              <div>
                运行时长<b>{{ duration }}</b>
              </div>
              <div>
                AI 请求<b>{{ calls }}</b>
              </div>
            </div>
            <div class="row">
              <button v-if="candidate" class="primary confirm" @click="tap">
                确认点击标记处
              </button>
              <button
                id="start"
                :class="running ? 'danger' : 'primary'"
                :disabled="busy || (!running && (!id || !frame || !ready))"
                @click="running ? stop('任务已停止', false) : start()"
              >
                <Square v-if="running" /><Play v-else />{{
                  running ? "停止任务" : "开始任务"
                }}
              </button>
            </div>
          </article>
          <article class="logbox">
            <div class="between">
              <h2 class="row"><ScrollText />运行日志</h2>
              <button @click="modal = '日志详情'"><List />详情</button>
            </div>
            <div class="logs">
              <div
                v-for="(l, i) in logs"
                :key="i"
                class="entry"
                :class="
                  /AI|DeepSeek/.test(l.msg)
                    ? 'purple'
                    : /等待|停止|暂停|未/.test(l.msg)
                      ? 'gray'
                      : /识别/.test(l.msg)
                        ? 'blue'
                        : ''
                "
              >
                <time>{{ l.time }}</time><Sparkles
                  v-if="/AI|DeepSeek/.test(l.msg)"
                /><Clock3
                  v-else-if="/等待|停止|暂停|未/.test(l.msg)"
                /><ScanLine v-else-if="/识别/.test(l.msg)" /><CircleCheck
                  v-else
                /><span>{{ l.msg }}</span>
              </div>
            </div>
          </article>
        </aside>
      </section>
    </div>
    <div v-if="modal" class="veil">
      <div class="modal" role="dialog" aria-modal="true">
        <div class="between">
          <h3>{{ modal }}</h3>
          <button title="关闭" @click="closeModal"><X /></button>
        </div>
        <template v-if="modal === '设置'">
          <div class="line">
            <label for="limit"
              >完成次数上限<small
                >0 表示不限，只统计点击“领取奖励”</small
              ></label
            ><input
              v-model.number="limit"
              id="limit"
              type="number"
              min="0"
              max="999999"
              :disabled="running"
            />
          </div>
          <div class="line">
            <label for="ai"
              >AI 辅助识别<small
                >连续三次未识别或两次点击未确认时，发送缩小的整屏截图至
                DeepSeek，可能产生费用。</small
              ></label
            ><input
              id="ai"
              type="checkbox"
              v-model="ai"
              :disabled="running || busy || !saved"
            />
          </div>
          <div class="between key-status">
            <label for="api-key">DeepSeek API Key</label>
            <span role="status" :class="{ stored: saved && !busy }">{{
              credentialState
            }}</span>
          </div>
          <div class="row">
            <input
              type="password"
              id="api-key"
              v-model="key"
              :disabled="running || busy"
              @input="feedback = ''"
              @keydown.enter.prevent="key.trim() && credential('save')"
              :placeholder="
                saved ? '留空保留原密钥，输入可替换' : '请输入 DeepSeek API Key'
              "
              autocomplete="off"
              @contextmenu.stop
            /><button
              v-if="key.trim()"
              class="primary"
              :disabled="running || busy"
              @click="credential('save')"
            >
              {{ saved ? "替换" : "保存" }}</button
            ><button
              v-else-if="saved"
              :disabled="running || busy"
              @click="credential('clear')"
            >
              移除
            </button>
          </div>
          <small v-if="feedback">{{ feedback }}</small>
          <template v-if="ai">
            <div class="line">
              <label for="cap"
                >AI 请求上限<small
                  >每次任务最多 30 次，间隔至少 30 秒</small
                ></label
              ><input
                id="cap"
                type="number"
                min="0"
                max="30"
                :disabled="running"
                v-model.number="cap"
              />
            </div>
            <div class="line">
              <label for="learn"
                >自动学习<small>仅学习经确认且点击有效的按钮</small></label
              ><input
                id="learn"
                type="checkbox"
                v-model="learn"
                :disabled="running"
              />
            </div>
          </template>
          <div class="line">
            <span>{{
              id
                ? "已学习 " + templates + " 个按钮模板"
                : "连接手机后可管理模板"
            }}</span><button
              :disabled="running || !templates || !id"
              @click="modal = '清除学习记录？'"
            >
              清除学习记录
            </button>
          </div>
          <small
            >{{
              !ready
                ? "请输入范围内的整数"
                : running
                  ? "请先停止任务再调整设置"
                  : "密钥需单独保存，其他设置自动保存"
            }}
            · 汽水畅行助手 2.1.4</small
          >
        </template>
        <div v-else-if="modal === '日志详情'" class="logs more">
          <small
            >点击失败导致暂停时，截图仅保存在本机，最多保留最近 10 次。</small
          >
          <div class="entry" v-for="(l, i) in logs" :key="i">
            <time>{{ l.time }}</time><span
              >{{ l.msg }}<small>{{ l.detail }}</small></span
            >
          </div>
        </div>
        <template v-else
          ><p>
            {{
              modal === "停止任务并退出？"
                ? "退出后会停止操作手机。"
                : "只清除当前设备的学习模板，内置模板会保留。"
            }}
          </p>
          <div class="end">
            <button @click="closeModal">取消</button
            ><button
              class="danger"
              @click="modal === '停止任务并退出？' ? quit() : library(true)"
            >
              {{ modal === "停止任务并退出？" ? "停止并退出" : "清除" }}
            </button>
          </div></template
        >
      </div>
    </div>
  </main>
</template>
<style src="./style.css"></style>
