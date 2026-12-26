<script setup lang="ts">
import { ref, computed, onMounted } from "vue";
import {
  LayoutDashboard,
  Smartphone,
  ScanLine,
  Layers,
  ScrollText,
  RefreshCw,
  Play,
  Square,
  Usb,
  Sun,
  Moon,
} from "@lucide/vue";
const invoke = (window as any).__TAURI__.core.invoke;
const windows = navigator.userAgent.includes("Windows");
const tabs = ["控制台", "设备管理", "智能识别", "模板库", "运行日志"],
  icons = [LayoutDashboard, Smartphone, ScanLine, Layers, ScrollText];
const page = ref(0),
  dark = ref(false),
  devices = ref<string[]>([]),
  id = ref(""),
  pkg = ref(""),
  frame = ref<any>(),
  logs = ref<string[]>([]),
  templates = ref<any[]>([]);
const running = ref(false),
  busy = ref(false),
  status = ref("等待连接"),
  key = ref(""),
  saved = ref(false),
  ai = ref(false),
  learn = ref(false),
  limit = ref(2),
  cap = ref(5),
  calls = ref(0),
  clicks = ref(0),
  scans = ref(0),
  candidate = ref(false),
  note = ref("");
const actions = { reward: "领取奖励", claim: "领取成功", close: "关闭广告" };
let epoch = 0,
  code = "",
  next = 0,
  miss = 0,
  fails = 0,
  timer: any,
  waiting = 0;
const hit = computed(() => frame.value?.hit);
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
function log(s: any) {
  note.value = String(s);
  logs.value.unshift(
    new Date().toLocaleTimeString("zh-CN", { hour12: false }) + "   " + s,
  );
  logs.value.length = Math.min(logs.value.length, 200);
}
const run = (op: string, cloud = false, name = "") =>
  invoke("run", { op, id: id.value, pkg: pkg.value, cloud, name, epoch });
async function refresh(switchUsb = false) {
  busy.value = true;
  try {
    devices.value = await run(switchUsb ? "switch_usb" : "devices");
    let list = devices.value.filter((d) => d.split(/\s+/)[1] == "device");
    id.value = list[0]?.split(/\s+/)[0] || "";
    unbind();
    log(
      id.value
        ? "请在手机打开任务页面，然后绑定应用"
        : devices.value.some(d => d.split(/\s+/)[1] === "unauthorized")
          ? "请解锁手机并允许此电脑进行 USB 调试"
          : devices.value.length ? "设备未就绪，请重新连接并刷新" : "未检测到设备，请检查 USB 数据线和调试设置",
    );
  } catch (e) {
    log(e);
  } finally {
    busy.value = false;
  }
}
function unbind() {
  pkg.value = "";
  frame.value = null;
  templates.value = [];
  status.value = id.value ? "待绑定" : "未连接";
}
async function bind() {
  busy.value = true;
  try {
    unbind();
    pkg.value = await run("bind");
    status.value = "就绪";
    log("已绑定 " + pkg.value);
    await library();
    await scan(false);
  } catch (e) {
    log(e);
  } finally {
    busy.value = false;
  }
}
async function library(name = "") {
  try {
    templates.value = await run(name ? "delete" : "library", false, name);
  } catch (e) {
    log(e);
  }
}
async function credential(op: string) {
  try {
    saved.value = await invoke("credential", { op, key: key.value });
    key.value = "";
    if (!saved.value) ai.value = false;
    if (op != "status")
      log(
        op == "test" ? "API 已连接" : saved.value ? "密钥已保存" : "已移除密钥",
      );
  } catch (e) {
    log(e);
  }
}
async function stop(reason = "已停止") {
  running.value = false;
  candidate.value = false;
  clearTimeout(timer);
  status.value = reason;
  busy.value = true;
  epoch = await invoke("reset");
  busy.value = false;
  log(reason);
}
function schedule(ms = 1600) {
  if (running.value) timer = setTimeout(() => scan(true), ms);
}
async function start() {
  epoch = await invoke("reset");
  running.value = true;
  clicks.value = scans.value = calls.value = miss = fails = waiting = 0;
  next = 0;
  code = "";
  status.value = "运行中";
  scan(true);
}
async function scan(auto: boolean) {
  let cloud=false;
  let e = epoch;
  try {
    cloud =
      auto &&
      ai.value &&
      miss >= 3 &&
      Date.now() > next &&
      calls.value < Math.min(cap.value, 30);
    if (cloud) next = Date.now() + 30000;
    const f = await run("scan", cloud, code);
    if (e != epoch || (auto && !running.value)) return;
    frame.value = f;
    scans.value++;
    fails = 0;
    if (f.wait) {
      const label=f.wait==="loading"?"数据加载中":"广告倒计时中";
      if(status.value!==label) log(label);
      status.value=label;
      miss=0;
      if(auto){
        if(++waiting>55)return stop("等待超时，请检查手机");
        schedule();
      }
      return;
    }
    if(auto)status.value="运行中";
    if (f.used) {
      calls.value++;
      code = f.code;
      log("DeepSeek 已分析当前页面");
    }
    if (!auto) {
      log(
        hit.value
          ? "预览识别到 " + actions[hit.value.action]
          : "预览完成，未发现按钮",
      );
      return;
    }
    if (!hit.value) {
      if (++miss >= 25) return stop("持续未识别，已暂停");
      waiting = 0;
      schedule();
      return;
    }
    miss = 0;
    if (f.confirm) {
      candidate.value = true;
      status.value = "等待确认";
      log("请核对图中标记，确认后才会点击");
      return;
    }
    await tap();
  } catch (err) {
    if (!auto) {log(err);return}
    if (e != epoch || !running.value) return;
    log(err);
    if (String(err).includes("前台") || ++fails >= 4)
      return stop("请检查设备或服务");
    if (cloud) {
      calls.value++;
      ai.value = false;
    }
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
    const result = await run("tap", learn.value);
    if (e != epoch) return;
    log(result);
    if (result.startsWith("已点击")) {
      clicks.value++;
      waiting = 0;
      await library();
      if (limit.value && clicks.value >= limit.value)
        return stop("已达点击上限");
    } else if (++waiting >= 20) return stop("长时间未确认目标");
    schedule();
  } catch (err) {
    if (e == epoch) {
      log(err);
      stop("请核对手机画面");
    }
  }
}
onMounted(async () => {
  epoch = await invoke("reset");
  credential("status");
  refresh();
});
</script>
<template>
  <div class="shell" :class="{ dark }">
    <aside>
      <h2><img src="../icon.png" />Abbot</h2>
      <button
        v-for="(t, i) in tabs"
        :class="{ active: i === page }"
        @click="page = i"
      >
        <component :is="icons[i]" />{{ t }}
      </button>
      <footer>
        <button @click="dark = !dark">
          <component :is="dark ? Sun : Moon" />{{
            dark ? "浅色" : "深色"
          }}模式</button
        >Abbot　2.0 · 预览版
      </footer>
    </aside>
    <main>
      <header>
        <h2>{{ tabs[page] }}</h2>
        <span class="pill select-none">●　{{ status }}</span>
      </header>
      <div class="bar">
        <Usb /><select
          v-model="id"
          @change="unbind"
          :disabled="running || busy"
        >
          <option value="">选择 Android 设备</option>
          <option
            v-for="d in devices"
            :value="d.split(/\s+/)[0]"
            :disabled="d.split(/\s+/)[1] != 'device'"
          >
            {{ d.split(" transport")[0] }}
          </option></select
        ><button @click="refresh()" :disabled="running || busy">
          <RefreshCw />刷新</button
        ><button :disabled="!id || running || busy" @click="bind">
          绑定并预览
        </button>
      </div>
      <div v-if="!page" class="grid">
        <section class="preview">
          <b>手机画面</b
          ><small>{{
            frame ? frame.w + " × " + frame.h : "仅在本机预览"
          }}</small>
          <div class="stage">
            <div
              v-if="frame"
              class="screen"
              :style="{ aspectRatio: frame.w + '/' + frame.h }"
            >
              <img :src="frame.src" /><i v-if="hit" :style="area"></i>
            </div>
            <div v-else class="empty">
              <Smartphone />
              <h3>等待手机画面</h3>
              <button v-if="windows && !devices.length" :disabled="busy || running"
                @click="refresh(true)">切换 USB 模式并重启 ADB</button>
              连接 USB 并允许调试<br />打开任务页面，点击绑定并预览
            </div>
          </div>
          <center>
            {{
              hit
                ? actions[hit.action] +
                  " · " +
                  Math.round(hit.score * 100) +
                  "%"
                : pkg || "尚未绑定应用"
            }}
          </center>
        </section>
        <div class="stack">
          <section>
            <b>本次任务</b
            ><small>{{ ai ? "本地优先 · AI 辅助" : "仅本地识别" }}</small>
            <div class="stats tabular-nums">
              <div v-for="(s, i) in ['识别次数', '已点击', 'AI 请求']">
                {{ s }}<strong>{{ [scans, clicks, calls][i] }}</strong>
              </div>
            </div>
            <label
              >点击上限　<em>0 不限</em
              ><input
                type="number"
                min="0"
                v-model.number="limit"
                :disabled="running"
            /></label>
            <div class="row">
              <button
                class="primary"
                :disabled="
                  busy ||
                  !pkg ||
                  running ||
                  limit < 0 ||
                  !Number.isInteger(limit)
                "
                @click="start"
              >
                <Play />开始任务</button
              ><button @click="stop()" :disabled="!running">
                <Square />停止
              </button>
            </div>
            <button v-if="candidate" class="primary" @click="tap">
              确认点击标记位置
            </button>
          </section>
          <section class="events">
            <b>最近动态</b>
            <p v-for="s in logs.slice(0, 5)">{{ s }}</p>
          </section>
        </div>
      </div>
      <section v-if="page == 1">
        <h3>Android · USB 调试</h3>
        <p>请先打开目标应用。绑定后切换应用会暂停任务。</p>
        <p v-for="d in devices">{{ d }}</p>
        <p>{{ pkg || "尚未绑定" }}</p>
      </section>
      <section v-if="page == 2">
        <h3>DeepSeek Flash</h3>
        <p>
          启用后，连续三次未识别时会将整张手机截图缩小并发送至
          DeepSeek。每次至少间隔 30 秒，候选操作需确认。可能产生 API 费用。
        </p>
        <div class="row">
          <input
            type="password"
            v-model="key"
            :placeholder="saved ? '已存入系统密钥库' : '输入个人 API Key'"
          /><button
            v-for="(v, k) in { save: '保存', test: '测试连接', clear: '清除' }"
            @click="credential(k)"
            :disabled="running"
          >
            {{ v }}
          </button>
        </div>
        <label
          >启用云端辅助<input
            type="checkbox"
            v-model="ai"
            :disabled="!saved || running"
        /></label>
        <label
          >单次任务请求上限（最多 30）<input
            v-model.number="cap"
            type="number"
            min="0"
            max="30"
            :disabled="running"
        /></label>
        <label
          >学习已确认且画面发生变化的按钮<input
            type="checkbox"
            v-model="learn"
            :disabled="running || !ai"
        /></label>
      </section>
      <section v-if="page == 3">
        <h3>内置模板 · 8</h3>
        <p>三种领奖按钮、领取成功、无新视频、关闭按钮、加载遮罩和倒计时</p>
        <h3>当前设备与应用 · {{ templates.length }} 个学习模板</h3>
        <div class="row" v-for="t in templates">
          <img :src="t.src" width="150" />{{
            t.name.includes("pending") ? "待确认 " + t.name[0] + "/3" : "已启用"
          }}
          · {{ t.name.includes("reward") ? "领取奖励" : "领取成功"
          }}<button :disabled="running" @click="library(t.name)">删除</button>
        </div>
      </section>
      <section v-if="page == 4">
        <p v-for="s in logs">{{ s }}</p>
      </section>
      <p v-if="page && page != 4">{{ note }}</p>
    </main>
  </div>
</template>
<style src="./style.css"></style>
