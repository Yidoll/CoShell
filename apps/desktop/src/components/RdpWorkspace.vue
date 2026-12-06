<script setup lang="ts">
import { nextTick, onBeforeUnmount, onMounted, ref, shallowRef } from 'vue';
import { rdpConfirm, rdpConnect, rdpDisconnect, rdpInput, rdpLogin, rdpRefresh } from '@/lib/backend/api';
import type { RdpProfile, RdpSessionEvent } from '@/lib/backend/types';
import type { RdpDisplayInput } from '@/lib/rdp-display';
import RdpDisplay from './RdpDisplay.vue';

const props = defineProps<{ profile: RdpProfile; active: boolean }>();
const display = ref<InstanceType<typeof RdpDisplay>>();
const sessionId = ref('');
const phase = ref<'connecting' | 'certificate' | 'login' | 'connected' | 'disconnected' | 'failed'>('connecting');
const certificate = shallowRef<Extract<RdpSessionEvent, { type: 'certificate' }>>();
const username = ref('');
const password = ref('');
const remember = ref(false);
const submitting = ref(false);
const stopping = ref(false);
const error = ref('');
let generation = 0;
let starting: Promise<void> | undefined;
let closing: Promise<boolean> | undefined;

const statusText = {
  connecting: '正在连接',
  certificate: '等待确认服务端证书',
  login: '等待登录',
  connected: '已连接',
  disconnected: '已断开',
  failed: '连接失败',
};
const errors = new Map([
  ['RDP_UNSUPPORTED', '当前客户端不支持内置远程桌面。'],
  ['RDP_SESSION_BUSY', '请先断开现有远程桌面会话。'],
  ['RDP_NOT_FOUND', '找不到保存的远程桌面目标。'],
  ['RDP_TARGET_UNREACHABLE', '无法访问远程主机。请检查地址、端口和网络。'],
  ['RDP_CONNECT_TIMEOUT', '连接超时。请检查网络或重试。'],
  ['RDP_CERTIFICATE_INVALID', '本次连接未通过服务端证书校验。'],
  ['RDP_AUTH_FAILED', 'Windows 拒绝登录。请核对用户名和密码后重试。'],
  ['RDP_CREDENTIAL_STORE_UNAVAILABLE', '无法读写 macOS 钥匙串。你仍可手动登录。'],
]);

function detail(code: unknown) {
  return typeof code === 'string' && errors.get(code) || '远程桌面连接中断，请重试。';
}
function hasLiveSession() { return phase.value !== 'failed' && phase.value !== 'disconnected'; }
function isBusy() { return stopping.value || hasLiveSession(); }
function update(event: RdpSessionEvent) {
  if (sessionId.value && event.sessionId !== sessionId.value) return;
  sessionId.value = event.sessionId;
  if (event.type === 'warning') { error.value = detail(event.code); return; }
  if (event.type === 'certificate') certificate.value = event;
  phase.value = event.type;
  submitting.value = false;
  if ('code' in event && event.code) error.value = detail(event.code);
  if (event.type !== 'login') password.value = '';
}
function start() {
  if (starting || closing) return;
  starting = connect().finally(() => { starting = undefined; });
}
async function connect() {
  const attempt = ++generation;
  sessionId.value = '';
  phase.value = 'connecting';
  certificate.value = undefined;
  password.value = '';
  remember.value = false;
  submitting.value = false;
  error.value = '';
  try {
    const result = await rdpConnect(props.profile.id, {
      status: event => { if (generation === attempt) update(event); },
      streamError: () => {
        if (generation === attempt && hasLiveSession() && !stopping.value) void streamFailed();
      },
      frame: frame => {
        if (generation !== attempt) return;
        if (display.value) display.value.applyFrame(frame);
        else void nextTick(() => { if (generation === attempt) display.value?.applyFrame(frame); });
      },
    });
    if (generation === attempt) sessionId.value = result.sessionId;
    else if (!result.reused) void rdpDisconnect(result.sessionId).catch(() => {});
  } catch (cause) {
    if (generation === attempt) {
      phase.value = 'failed';
      error.value = detail(cause);
    }
  }
}
async function answer(accepted: boolean) {
  if (!certificate.value || !sessionId.value || submitting.value) return;
  const attempt = generation;
  submitting.value = true;
  try { await rdpConfirm(sessionId.value, certificate.value.fingerprint, accepted); }
  catch (cause) {
    if (generation === attempt) { submitting.value = false; error.value = detail(cause); }
  }
}
async function login() {
  if (!sessionId.value || submitting.value || !username.value.trim()) return;
  const attempt = generation;
  submitting.value = true;
  const credentials = { username: username.value.trim(), password: password.value, save: remember.value };
  password.value = '';
  try { await rdpLogin(sessionId.value, credentials); }
  catch (cause) {
    if (generation === attempt) { submitting.value = false; error.value = detail(cause); }
  }
}
function stop() {
  if (!closing) {
    stopping.value = true;
    closing = disconnect().finally(() => { stopping.value = false; closing = undefined; });
  }
  return closing;
}
async function disconnect() {
  await starting;
  const id = sessionId.value;
  password.value = '';
  if (id && hasLiveSession()) {
    try { await rdpDisconnect(id); }
    catch (cause) {
      if (hasLiveSession()) {
        error.value = detail(cause);
        return false;
      }
    }
  }
  generation++;
  sessionId.value = '';
  phase.value = 'disconnected';
  submitting.value = false;
  return true;
}
function sendInput(id: string) {
  return async (input: RdpDisplayInput) => {
    try { await rdpInput(id, input); }
    catch (cause) { if (id === sessionId.value && !stopping.value) throw cause; }
  };
}
async function streamFailed() {
  const attempt = generation;
  const stopped = await stop();
  if (stopped && generation === attempt + 1 && phase.value === 'disconnected') {
    phase.value = 'failed';
    error.value = '远程桌面画面或输入连接中断，请重新连接。';
  }
}
function refresh() {
  const id = sessionId.value;
  if (id) void rdpRefresh(id).catch(() => {
    if (id === sessionId.value && phase.value === 'connected' && !stopping.value) void streamFailed();
  });
}

defineExpose({ isBusy, stop });
onMounted(start);
onBeforeUnmount(() => { void stop(); });
</script>

<template>
  <section class="rdp-workspace" role="tabpanel" :aria-label="profile.name" :inert="!active">
    <header class="rdp-toolbar">
      <p role="status">{{ statusText[phase] }}</p>
      <button v-if="isBusy()" type="button" :disabled="stopping" @click="stop">{{ phase === 'connected' ? '断开' : '取消连接' }}</button>
      <button v-else data-test="rdp-retry" type="button" @click="start">重新连接</button>
    </header>
    <p v-if="error" class="inline-error" role="alert">{{ error }}</p>
    <section v-if="phase === 'certificate' && certificate" data-test="rdp-certificate" class="rdp-dialog" aria-label="服务端证书">
      <h2>确认服务端证书</h2>
      <p>{{ certificate.target }} · {{ certificate.reason === 'nameMismatch' ? '证书名称与目标不匹配' : '系统无法信任此证书' }}</p>
      <p class="rdp-fingerprint">SHA-256 指纹 <code>{{ certificate.fingerprint }}</code></p>
      <div class="rdp-actions">
        <button data-test="rdp-reject" type="button" :disabled="submitting" @click="answer(false)">拒绝</button>
        <button data-test="rdp-accept" class="primary-button" type="button" :disabled="submitting" @click="answer(true)">仅本次信任</button>
      </div>
    </section>
    <form v-if="phase === 'login'" class="rdp-dialog" data-test="rdp-login" @submit.prevent="login">
      <h2>登录 Windows</h2>
      <label>用户名<input v-model="username" data-test="rdp-username" autocomplete="username" required maxlength="256" :disabled="submitting"></label>
      <label>密码<input v-model="password" data-test="rdp-password" type="password" autocomplete="off" required :disabled="submitting"></label>
      <label class="rdp-check"><input v-model="remember" type="checkbox" :disabled="submitting"> 保存到 macOS 钥匙串</label>
      <button class="primary-button" type="submit" :disabled="submitting">登录</button>
    </form>
    <div v-if="isBusy()" v-show="phase === 'connected'" class="rdp-surface">
      <RdpDisplay :key="sessionId" ref="display" :active="active && phase === 'connected' && !stopping" :send-input="sendInput(sessionId)" @refresh="refresh" @input-error="streamFailed" />
    </div>
  </section>
</template>

<style scoped>
.rdp-workspace { display:flex; flex-direction:column; height:max(360px, calc(100vh - 156px)); gap:12px; }
.rdp-toolbar { display:flex; justify-content:space-between; align-items:center; }
.rdp-toolbar p { margin:0; }
.rdp-dialog { display:grid; align-self:center; gap:12px; width:min(100%, 460px); padding:16px; border:1px solid var(--border); border-radius:8px; }
.rdp-dialog h2, .rdp-dialog p { margin:0; }
.rdp-dialog label:not(.rdp-check) { display:grid; gap:6px; }
.rdp-fingerprint { overflow-wrap:anywhere; }
.rdp-actions { display:flex; justify-content:flex-end; gap:8px; }
.rdp-surface { flex:1; min-height:0; overflow:hidden; }
</style>
