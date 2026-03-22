const state = {
  sessionId: null,
  sessionTitle: "欢迎使用 AI 对话",
  sessions: [],
  messages: [],
  messagesOffset: 0,
  hasMoreMessages: false,
  messagesCount: 0,
  searchKeyword: "",
  appliedSearchKeyword: "",
  sessionsOffset: 0,
  hasMoreSessions: false,
  sessionsCount: 0,
  loadingSessions: false,
  loadingMoreSessions: false,
  loadingMessages: false,
  loadingMoreMessages: false,
  sending: false,
  deleting: false,
  contextMenuSessionId: null,
  deletingSessionId: null,
  toastTimer: null,
};

const els = {
  newChatBtn: document.getElementById("new-chat-btn"),
  searchInput: document.getElementById("search-input"),
  sessionList: document.getElementById("session-list"),
  messagePanel: document.getElementById("message-panel"),
  messageList: document.getElementById("message-list"),
  emptyState: document.getElementById("empty-state"),
  chatTitle: document.getElementById("chat-title"),
  headerDeleteBtn: document.getElementById("header-delete-btn"),
  chatForm: document.getElementById("chat-form"),
  chatInput: document.getElementById("chat-input"),
  sendBtn: document.getElementById("send-btn"),
  sendBtnIcon: document.querySelector(".send-btn-icon"),
  sendBtnLoading: document.querySelector(".send-btn-loading"),
  statusText: document.getElementById("status-text"),
  toast: document.getElementById("toast"),
  contextMenu: document.getElementById("context-menu"),
  deleteSessionBtn: document.getElementById("delete-session-btn"),
  deleteModal: document.getElementById("delete-modal"),
  cancelDeleteBtn: document.getElementById("cancel-delete-btn"),
  confirmDeleteBtn: document.getElementById("confirm-delete-btn"),
};

init().catch((error) => {
  showStatus(error.message || "页面初始化失败", "error");
});

async function init() {
  bindEvents();
  hydrateFromUrl();
  render();
  await loadSessions({ reset: true });
  if (state.sessionId) {
    await selectSession(state.sessionId, { syncUrl: false });
  }
}

function bindEvents() {
  els.newChatBtn.addEventListener("click", () => {
    resetToNewChat();
    showStatus("已切换到新建会话");
    els.chatInput.focus();
  });

  els.searchInput.addEventListener("input", () => {
    state.searchKeyword = els.searchInput.value;
  });

  els.searchInput.addEventListener("keydown", (event) => {
    if (event.key === "Enter") {
      event.preventDefault();
      state.searchKeyword = els.searchInput.value;
      applySessionSearch().catch((error) => showStatus(error.message || "搜索失败", "error"));
    }
  });

  els.sessionList.addEventListener("scroll", () => {
    maybeLoadMoreSessions().catch((error) => showStatus(error.message || "加载更多失败", "error"));
  });

  els.messagePanel.addEventListener("scroll", () => {
    maybeLoadMoreMessages().catch((error) => showStatus(error.message || "加载更多消息失败", "error"));
  });

  els.chatForm.addEventListener("submit", async (event) => {
    event.preventDefault();
    await sendMessage();
  });

  els.chatInput.addEventListener("keydown", (event) => {
    if (event.key === "Enter" && !event.shiftKey) {
      event.preventDefault();
      els.chatForm.requestSubmit();
    }
  });

  els.deleteSessionBtn.addEventListener("click", async () => {
    const sessionId = state.contextMenuSessionId;
    hideContextMenu();
    if (!sessionId) return;
    openDeleteModal(sessionId);
  });

  els.headerDeleteBtn.addEventListener("click", () => {
    if (!state.sessionId) return;
    openDeleteModal(state.sessionId);
  });

  els.cancelDeleteBtn.addEventListener("click", () => {
    if (state.deleting) return;
    closeDeleteModal();
  });

  els.confirmDeleteBtn.addEventListener("click", async () => {
    const sessionId = state.deletingSessionId;
    if (!sessionId) return;
    await deleteSession(sessionId);
  });

  document.addEventListener("click", (event) => {
    if (!els.contextMenu.contains(event.target)) {
      hideContextMenu();
    }
  });

  els.deleteModal.addEventListener("click", (event) => {
    if (event.target === els.deleteModal && !state.deleting) {
      closeDeleteModal();
    }
  });

  window.addEventListener("popstate", async () => {
    const nextSessionId = getUrlSessionId();
    if (!nextSessionId) {
      resetToNewChat({ syncUrl: false });
      showStatus("已切换到新建会话");
      return;
    }
    await selectSession(nextSessionId, { syncUrl: false });
  });
}

async function applySessionSearch() {
  state.appliedSearchKeyword = state.searchKeyword.trim();
  await loadSessions({ reset: true, selectId: state.sessionId });
}

async function maybeLoadMoreSessions() {
  if (state.loadingSessions || state.loadingMoreSessions || !state.hasMoreSessions) {
    return;
  }
  const nearBottom =
    els.sessionList.scrollTop + els.sessionList.clientHeight >= els.sessionList.scrollHeight - 24;
  if (!nearBottom) {
    return;
  }
  await loadSessions({ append: true, selectId: state.sessionId });
}

async function loadSessions(options = {}) {
  const { reset = false, append = false, selectId } = options;
  const keyword = state.appliedSearchKeyword.trim();
  const offset = append ? state.sessionsOffset : 0;
  const params = new URLSearchParams();
  if (keyword) {
    params.set("keyword", keyword);
  }
  params.set("offset", String(offset));
  const url = `/api/sessions?${params.toString()}`;
  let errorMessage = "";
  if (append) {
    state.loadingMoreSessions = true;
    renderSessions();
  } else {
    state.loadingSessions = true;
    state.loadingMoreSessions = false;
    if (reset) {
      state.sessions = [];
      state.sessionsOffset = 0;
      state.hasMoreSessions = false;
    }
    render();
  }
  try {
    const response = await fetchJson(url);
    const items = Array.isArray(response?.items) ? response.items : [];
    state.sessions = append ? state.sessions.concat(items) : items;
    state.sessionsOffset = state.sessions.length;
    state.hasMoreSessions = Boolean(response?.has_more);
    state.sessionsCount = Number.isFinite(response?.count) ? response.count : state.sessions.length;
    if (selectId) {
      const match = state.sessions.find((item) => item.id === selectId);
      if (match) {
        state.sessionId = match.id;
        state.sessionTitle = match.title;
      }
    } else if (state.sessionId) {
      const current = state.sessions.find((item) => item.id === state.sessionId);
      if (current) {
        state.sessionTitle = current.title;
      }
    }
  } catch (error) {
    if (!append) {
      state.sessions = [];
      state.sessionsOffset = 0;
      state.hasMoreSessions = false;
      state.sessionsCount = 0;
    }
    errorMessage = error.message || "加载会话失败";
    showStatus(errorMessage, "error");
  } finally {
    if (append) {
      state.loadingMoreSessions = false;
    } else {
      state.loadingSessions = false;
    }
    if (errorMessage) {
      renderSearch();
      renderSessions(errorMessage);
      renderMessages();
      renderComposer();
      renderDeleteModal();
      renderHeaderActions();
      els.chatTitle.textContent = state.sessionTitle || "欢迎使用 AI 对话";
      return;
    }
    render();
  }
}

async function selectSession(sessionId, options = {}) {
  const { syncUrl = true } = options;
  state.sessionId = sessionId;
  const current = state.sessions.find((item) => item.id === sessionId);
  state.sessionTitle = current ? current.title : "会话详情";
  state.messages = [];
  state.messagesOffset = 0;
  state.hasMoreMessages = false;
  state.messagesCount = 0;
  state.loadingMoreMessages = false;
  if (syncUrl) {
    setUrlSessionId(sessionId);
  }
  try {
    await loadMessages({ reset: true, scrollToBottom: true });
  } catch (error) {
    if ((error.message || "").includes("session not found")) {
      resetToNewChat();
      showStatus("对话不存在，已回到新建会话", "error");
      return;
    }
    showStatus(error.message || "加载会话消息失败", "error");
  }
}

async function maybeLoadMoreMessages() {
  if (!state.sessionId || state.loadingMessages || state.loadingMoreMessages || !state.hasMoreMessages) {
    return;
  }
  if (els.messagePanel.scrollTop > 24) {
    return;
  }
  const previousScrollHeight = els.messagePanel.scrollHeight;
  const previousScrollTop = els.messagePanel.scrollTop;
  await loadMessages({
    append: true,
    preserveScroll: {
      top: previousScrollTop,
      height: previousScrollHeight,
    },
  });
}

async function loadMessages(options = {}) {
  const { reset = false, append = false, scrollToBottom = false, preserveScroll = null } = options;
  if (!state.sessionId) {
    state.messages = [];
    state.messagesOffset = 0;
    state.hasMoreMessages = false;
    state.messagesCount = 0;
    renderMessages();
    return;
  }
  const offset = append ? state.messagesOffset : 0;
  const url = `/api/sessions/${state.sessionId}/messages?offset=${offset}`;
  let errorMessage = "";
  if (append) {
    state.loadingMoreMessages = true;
    renderMessages();
  } else {
    state.loadingMessages = true;
    state.loadingMoreMessages = false;
    if (reset) {
      state.messages = [];
      state.messagesOffset = 0;
      state.hasMoreMessages = false;
      state.messagesCount = 0;
    }
    render();
  }
  try {
    const response = await fetchJson(url);
    const items = Array.isArray(response?.items) ? response.items.slice().reverse() : [];
    state.messages = append ? items.concat(state.messages) : items;
    state.messagesOffset = state.messages.length;
    state.hasMoreMessages = Boolean(response?.has_more);
    state.messagesCount = Number.isFinite(response?.count) ? response.count : state.messages.length;
  } catch (error) {
    if (!append) {
      state.messages = [];
      state.messagesOffset = 0;
      state.hasMoreMessages = false;
      state.messagesCount = 0;
    }
    errorMessage = error.message || "加载会话消息失败";
    throw error;
  } finally {
    if (append) {
      state.loadingMoreMessages = false;
      renderMessages(errorMessage);
      if (!errorMessage && preserveScroll) {
        const delta = els.messagePanel.scrollHeight - preserveScroll.height;
        els.messagePanel.scrollTop = preserveScroll.top + delta;
      }
      return;
    }
    state.loadingMessages = false;
    if (errorMessage) {
      render();
      return;
    }
    render();
    if (scrollToBottom) {
      scrollMessagesToBottom();
    }
  }
}

async function sendMessage() {
  const content = els.chatInput.value.trim();
  if (!content || state.sending) return;

  state.sending = true;
  showStatus("发送中...");
  renderComposer();

  const body = {
    model: "gpt-4o-mini",
    messages: buildRequestMessages(content),
    stream: false,
  };

  const headers = {
    "Content-Type": "application/json",
  };
  if (state.sessionId) {
    headers.session_id = state.sessionId;
  }

  try {
    const response = await fetchJson("/api/chat", {
      method: "POST",
      headers,
      body: JSON.stringify(body),
    });

    state.sessionId = response.session_id || state.sessionId;
    state.sessionTitle = response.session_title || state.sessionTitle || "会话";
    els.chatInput.value = "";
    if (state.sessionId) {
      setUrlSessionId(state.sessionId);
    }
    await loadSessions({ reset: true, selectId: state.sessionId });
    if (state.sessionId) {
      await selectSession(state.sessionId, { syncUrl: false });
    }
    showStatus("已完成回复", "success");
  } catch (error) {
    showStatus(error.message || "发送失败", "error");
  } finally {
    state.sending = false;
    renderComposer();
  }
}

async function deleteSession(sessionId) {
  state.deleting = true;
  renderDeleteModal();
  try {
    const response = await fetch(`/api/sessions/${sessionId}`, {
      method: "DELETE",
    });
    if (!response.ok) {
      const message = await readErrorMessage(response);
      throw new Error(message);
    }
    if (state.sessionId === sessionId) {
      resetToNewChat();
    }
    await loadSessions({ reset: true });
    state.deleting = false;
    closeDeleteModal(true);
    showStatus("会话已删除", "success");
  } catch (error) {
    showStatus(error.message || "删除失败", "error");
  } finally {
    state.deleting = false;
    renderDeleteModal();
  }
}

function render() {
  renderSearch();
  renderSessions();
  renderMessages();
  renderComposer();
  renderDeleteModal();
  renderHeaderActions();
  els.chatTitle.textContent = state.sessionTitle || "欢迎使用 AI 对话";
}

function renderSearch() {
  els.searchInput.disabled = false;
  if (els.searchInput.value !== state.searchKeyword) {
    els.searchInput.value = state.searchKeyword;
  }
}

function renderSessions(errorMessage) {
  if (errorMessage) {
    els.sessionList.innerHTML = `<div class="error-text">${escapeHtml(errorMessage)}</div>`;
    return;
  }

  if (state.loadingSessions) {
    els.sessionList.innerHTML = '<div class="loading-text">加载中...</div>';
    return;
  }

  if (state.sessions.length === 0) {
    els.sessionList.innerHTML = state.appliedSearchKeyword
      ? '<div class="empty-list">没有匹配的历史会话。</div>'
      : '<div class="empty-list">暂无会话，点击“新建会话”开始。</div>';
    return;
  }

  els.sessionList.innerHTML = "";
  state.sessions.forEach((session) => {
    const item = document.createElement("button");
    item.type = "button";
    item.className = `session-item${session.id === state.sessionId ? " active" : ""}`;
    item.innerHTML = `
      <div class="session-title">${escapeHtml(session.title || "未命名会话")}</div>
      <div class="session-meta">${escapeHtml(formatTime(session.updated_at))}</div>
    `;
    item.addEventListener("click", () => {
      selectSession(session.id).catch((error) => showStatus(error.message || "加载失败"));
    });
    item.addEventListener("contextmenu", (event) => {
      event.preventDefault();
      openContextMenu(event.clientX, event.clientY, session.id);
    });
    els.sessionList.appendChild(item);
  });

  if (state.loadingMoreSessions) {
    const loading = document.createElement("div");
    loading.className = "loading-text";
    loading.textContent = "加载更多中...";
    els.sessionList.appendChild(loading);
  }
}

function renderMessages() {
  els.messageList.innerHTML = "";
  if (state.loadingMessages) {
    els.emptyState.classList.add("hidden");
    els.messageList.innerHTML = '<div class="loading-text">加载消息中...</div>';
    return;
  }
  if (state.messages.length === 0) {
    els.emptyState.classList.remove("hidden");
    return;
  }
  els.emptyState.classList.add("hidden");

  if (state.loadingMoreMessages) {
    const loading = document.createElement("div");
    loading.className = "loading-text";
    loading.textContent = "加载更多消息中...";
    els.messageList.appendChild(loading);
  }

  state.messages.forEach((message) => {
    const row = document.createElement("div");
    const role = message.role === "user" ? "user" : "assistant";
    row.className = `message-row ${role}`;
    row.innerHTML = role === "user"
      ? `
        <div class="bubble user">${escapeHtml(message.content)}</div>
        <div class="avatar user">U</div>
      `
      : `
        <div class="avatar assistant">AI</div>
        <div class="bubble assistant">${escapeHtml(message.content)}</div>
      `;
    els.messageList.appendChild(row);
  });
}

function renderComposer() {
  els.sendBtn.disabled = state.sending;
  els.chatInput.disabled = state.sending;
  els.sendBtnIcon.classList.toggle("hidden", state.sending);
  els.sendBtnLoading.classList.toggle("hidden", !state.sending);
}

function renderHeaderActions() {
  els.headerDeleteBtn.classList.toggle("hidden", !state.sessionId);
  els.headerDeleteBtn.disabled = state.deleting || state.loadingMessages || state.loadingMoreMessages;
}

function openContextMenu(x, y, sessionId) {
  state.contextMenuSessionId = sessionId;
  els.contextMenu.style.left = `${x}px`;
  els.contextMenu.style.top = `${y}px`;
  els.contextMenu.classList.remove("hidden");
}

function hideContextMenu() {
  state.contextMenuSessionId = null;
  els.contextMenu.classList.add("hidden");
}

function openDeleteModal(sessionId) {
  state.deletingSessionId = sessionId;
  els.deleteModal.classList.remove("hidden");
  renderDeleteModal();
}

function closeDeleteModal(force = false) {
  if (state.deleting && !force) return;
  els.deleteModal.classList.add("hidden");
  state.deletingSessionId = null;
  renderDeleteModal();
}

function scrollMessagesToBottom() {
  els.messagePanel.scrollTop = els.messagePanel.scrollHeight;
}

async function fetchJson(url, options) {
  const response = await fetch(url, options);
  const text = await response.text();
  const data = text ? JSON.parse(text) : null;
  if (!response.ok) {
    throw new Error(readErrorMessageFromData(data) || `请求失败: ${response.status}`);
  }
  return data;
}

async function readErrorMessage(response) {
  const text = await response.text();
  if (!text) return `请求失败: ${response.status}`;
  try {
    const data = JSON.parse(text);
    return readErrorMessageFromData(data) || `请求失败: ${response.status}`;
  } catch {
    return text;
  }
}

function readErrorMessageFromData(data) {
  if (!data || typeof data !== "object") return "";
  if (typeof data.error === "string") return data.error;
  if (data.error && typeof data.error.message === "string") return data.error.message;
  return "";
}

function showStatus(message, type = "info") {
  if (type === "success") {
    showToast(message);
    els.statusText.textContent = "AI 可能会产生不准确的信息，请以实际情况为准。";
    els.statusText.classList.remove("error", "success");
    return;
  }
  els.statusText.textContent = message;
  els.statusText.classList.remove("error", "success");
  if (type === "error") {
    els.statusText.classList.add(type);
  }
}

function showToast(message) {
  if (state.toastTimer) {
    window.clearTimeout(state.toastTimer);
  }
  els.toast.textContent = message;
  els.toast.classList.remove("hidden");
  state.toastTimer = window.setTimeout(() => {
    els.toast.classList.add("hidden");
    state.toastTimer = null;
  }, 5000);
}

function hydrateFromUrl() {
  const sessionId = getUrlSessionId();
  if (!sessionId) {
    resetToNewChat({ syncUrl: false });
    return;
  }
  state.sessionId = sessionId;
}

function getUrlSessionId() {
  const url = new URL(window.location.href);
  return url.searchParams.get("session_id");
}

function setUrlSessionId(sessionId) {
  const url = new URL(window.location.href);
  url.searchParams.set("session_id", sessionId);
  window.history.replaceState({}, "", url);
}

function clearUrlSessionId() {
  const url = new URL(window.location.href);
  url.searchParams.delete("session_id");
  window.history.replaceState({}, "", url);
}

function resetToNewChat(options = {}) {
  const { syncUrl = true } = options;
  state.sessionId = null;
  state.sessionTitle = "新建会话";
  state.messages = [];
  state.messagesOffset = 0;
  state.hasMoreMessages = false;
  state.messagesCount = 0;
  state.loadingMessages = false;
  state.loadingMoreMessages = false;
  hideContextMenu();
  if (!state.deleting) {
    closeDeleteModal();
  }
  if (syncUrl) {
    clearUrlSessionId();
  }
  render();
}

function renderDeleteModal() {
  els.confirmDeleteBtn.disabled = state.deleting;
  els.cancelDeleteBtn.disabled = state.deleting;
  els.confirmDeleteBtn.textContent = state.deleting ? "删除中..." : "确认删除";
}

function buildRequestMessages(content) {
  const history = state.messages
    .slice(-5)
    .map((message) => ({
      role: message.role,
      content: message.content,
    }));
  history.push({
    role: "user",
    content,
  });
  return history;
}

function formatTime(timestamp) {
  if (!timestamp) return "";
  const date = new Date(timestamp);
  const now = new Date();
  const sameDay = date.toDateString() === now.toDateString();
  if (sameDay) {
    return date.toLocaleTimeString("zh-CN", {
      hour: "2-digit",
      minute: "2-digit",
    });
  }
  return date.toLocaleDateString("zh-CN", {
    month: "short",
    day: "numeric",
  });
}

function escapeHtml(value) {
  return String(value)
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;")
    .replaceAll("'", "&#39;");
}
