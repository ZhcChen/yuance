// @ts-check

import {
  ApiError,
  createApiClient,
} from '@yuance/frontend-api-client';
import { createBrowserApiTransport } from '../platform/browser/api-transport.js';
import { createBrowserEvents } from '../platform/browser/events.js';

export { ApiError };

/** @typedef {{ id: number, username: string, display_name: string, is_super_admin: boolean }} AuthUser */
/** @typedef {{ project_key: string, pending_count: number }} TopbarProjectBadge */
/** @typedef {{ key: string, name: string, pending_count: number }} TopbarCurrentProject */
/** @typedef {{ key: string, name: string, pending_count: number }} TopbarProjectOption */
/** @typedef {{ id: string, title: string, description: string, path: string }} TopbarSystemLink */
/** @typedef {{ requirements_count: number, tasks_count: number, bugs_count: number, notifications_count: number, project_badges: TopbarProjectBadge[], project_options: TopbarProjectOption[], system_links: TopbarSystemLink[], current_project: TopbarCurrentProject | null }} TopbarStatus */
/** @typedef {{ kind: 'work_item', project_key: string, work_item_key: string, comment_id: number | null }} NotificationTarget */
/** @typedef {{ id: number, kind: string, title: string, body: string, actor: string, created_at: string, read: boolean, target: NotificationTarget | null }} NotificationItem */
/** @typedef {{ items: NotificationItem[], unread_count: number, pending_count: number, filter: string, page: number, per_page: number, total_items: number, total_pages: number }} NotificationFeed */
/** @typedef {{ notification_id: number, read: boolean, target: NotificationTarget | null }} NotificationTargetPayload */
/** @typedef {{ key: string, item_type: string, title: string, status: string, priority: string, project_key: string, project_name: string, assignee: string, due_date: string, updated_at: string }} WorkItemSummary */
/** @typedef {{ key: string, item_type: string, title: string, description: string, status: string, priority: string, project_key: string, project_name: string, parent_item_key: string, parent_title: string, assignee_username: string, assignee: string, reporter: string, reporter_username: string, due_date: string, created_at: string, updated_at: string, deleted_at: string }} WorkItemDetail */
/** @typedef {{ id: number, parent_comment_id: number | null, parent_author: string, body: string, body_format: string, author: string, author_username: string, created_at: string, updated_at: string, is_flow: boolean, is_draft: boolean }} WorkItemComment */
/** @typedef {{ id: number, filename: string, content_type: string, byte_size: number, status: string, created_by: string, created_at: string }} Attachment */
/** @typedef {{ method: string, url: string, headers: Array<[string, string]> }} SignedObjectRequest */
/** @typedef {{ attachment: Attachment, request: SignedObjectRequest, expires_in_seconds: number }} AttachmentSignedUrl */
/** @typedef {{ title?: string, description?: string, status?: string, priority?: string, assigneeUsername?: string, dueDate?: string, parentItemKey?: string }} WorkItemUpdatePayload */
/** @typedef {{ status: string, assigneeUsername: string, body: string, sourceCommentId?: number | null }} WorkItemHandoffPayload */
/** @typedef {{ body: string, bodyFormat?: string, parentCommentId?: number | null }} CommentRequestPayload */
/** @typedef {{ originalFilename: string, contentType: string, byteSize: number }} AttachmentCreatePayload */
/** @typedef {{ expiresInSeconds?: number }} SignedUrlOptions */
/** @typedef {{ kind: string, key: string, title: string, context: string, target: string, updated_at: string }} SearchResult */

const browserApiTransport = createBrowserApiTransport();
const browserEvents = createBrowserEvents();

export const redirectToLogin = browserApiTransport.redirectToLogin;
export const restorePendingReturnToHash = browserApiTransport.restorePendingReturnToHash;
export const refreshCsrfToken = browserApiTransport.refreshCsrfToken;
export const clearCsrfToken = browserApiTransport.clearCsrfToken;
export const fetchJson = browserApiTransport.request;

const apiClient = createApiClient({
  request: fetchJson,
  prepareWrite: async () => {
    await browserApiTransport.prepareWrite();
  },
});

export const getCurrentUser = /** @type {() => Promise<AuthUser>} */ (apiClient.getCurrentUser);

export const getTopbarStatus = /** @type {() => Promise<TopbarStatus>} */ (apiClient.getTopbarStatus);
export const getDashboard = apiClient.getDashboard;
export const getSystemDashboard = apiClient.getSystemDashboard;
export const getSystemPermissions = apiClient.getSystemPermissions;
export const getSystemDatabaseStats = apiClient.getSystemDatabaseStats;
export const getSystemAuditLogs = apiClient.getSystemAuditLogs;
export const getSystemApiDocs = apiClient.getSystemApiDocs;
export const getSystemUsersView = apiClient.getSystemUsersView;
export const getSystemRolesView = apiClient.getSystemRolesView;
export const getSystemStorageView = apiClient.getSystemStorageView;
export const getSystemOpenApiView = apiClient.getSystemOpenApiView;
export const createSystemApiToken = apiClient.createSystemApiToken;
export const updateSystemApiToken = apiClient.updateSystemApiToken;
export const deleteSystemApiToken = apiClient.deleteSystemApiToken;
export const getSystemReleasesView = apiClient.getSystemReleasesView;
export const updateSystemReleaseSettings = apiClient.updateSystemReleaseSettings;
export const createSystemRelease = apiClient.createSystemRelease;
export const updateSystemRelease = apiClient.updateSystemRelease;
export const verifySystemRelease = apiClient.verifySystemRelease;
export const withdrawSystemRelease = apiClient.withdrawSystemRelease;
export const createSystemReleaseAsset = apiClient.createSystemReleaseAsset;
export const getSystemReleaseAssetUploadUrl = apiClient.getSystemReleaseAssetUploadUrl;
export const markSystemReleaseAssetUploaded = apiClient.markSystemReleaseAssetUploaded;
export const getSystemReleaseAssetDownloadUrl = apiClient.getSystemReleaseAssetDownloadUrl;
export const deleteSystemReleaseAsset = apiClient.deleteSystemReleaseAsset;
export const saveStorageConfig = apiClient.saveStorageConfig;
export const probeStorageConfig = apiClient.probeStorageConfig;
export const initializeStorageConfig = apiClient.initializeStorageConfig;
export const rollbackStorageConfig = apiClient.rollbackStorageConfig;
export const createSystemRole = apiClient.createSystemRole;
export const updateSystemRoleStatus = apiClient.updateSystemRoleStatus;
export const updateSystemRolePermissions = apiClient.updateSystemRolePermissions;
export const createSystemUser = apiClient.createSystemUser;
export const updateSystemUserStatus = apiClient.updateSystemUserStatus;
export const updateSystemUserRole = apiClient.updateSystemUserRole;
export const resetSystemUserPassword = apiClient.resetSystemUserPassword;
export const assignSystemUserProjects = apiClient.assignSystemUserProjects;
export const removeSystemUserProjects = apiClient.removeSystemUserProjects;
export const removeSystemUserProject = apiClient.removeSystemUserProject;
export const updateSystemUserProjectRole = apiClient.updateSystemUserProjectRole;

export const getProjects = /** @type {(query?: { status?: string, q?: string, page?: number, perPage?: number }) => Promise<{ items: Array<{ key: string, name: string, status: string, owner: string, owner_username: string, work_item_count: number, active_work_item_count: number, pending_requirements: number, pending_tasks: number, pending_bugs: number, updated_at: string }>, pagination: { page: number, per_page: number, total_items: number, total_pages: number } }>} */ (apiClient.getProjects);
export const createProject = apiClient.createProject;
export const getProject = apiClient.getProject;
export const getProjectMembers = apiClient.getProjectMembers;
export const getProjectMemberCandidates = apiClient.getProjectMemberCandidates;
export const getTimeManagementOverview = apiClient.getTimeManagementOverview;
export const getTimeManagementChanges = apiClient.getTimeManagementChanges;
export const getTimeManagementMembers = apiClient.getTimeManagementMembers;
export const restoreTimeManagementChange = apiClient.restoreTimeManagementChange;
export const getProjectTimeAllocations = apiClient.getProjectTimeAllocations;
export const createProjectTimeAllocation = apiClient.createProjectTimeAllocation;
export const updateProjectTimeAllocation = apiClient.updateProjectTimeAllocation;
export const deleteProjectTimeAllocation = apiClient.deleteProjectTimeAllocation;
export const updateProject = apiClient.updateProject;
export const addProjectMember = apiClient.addProjectMember;
export const addProjectMembers = apiClient.addProjectMembers;
export const updateProjectMemberRole = apiClient.updateProjectMemberRole;
export const removeProjectMember = apiClient.removeProjectMember;
export const getProjectCycles = apiClient.getProjectCycles;
export const getProjectCycle = apiClient.getProjectCycle;
export const createProjectCycle = apiClient.createProjectCycle;
export const updateProjectCycle = apiClient.updateProjectCycle;
export const closeProjectCycle = apiClient.closeProjectCycle;
export const getProjectPersonalAnalysis = apiClient.getProjectPersonalAnalysis;
export const getProjectAttachments = apiClient.getProjectAttachments;
export const getProjectAttachmentPreview = apiClient.getProjectAttachmentPreview;
export const createProjectAttachment = apiClient.createProjectAttachment;
export const getProjectAttachmentUploadUrl = apiClient.getProjectAttachmentUploadUrl;
export const markProjectAttachmentUploaded = apiClient.markProjectAttachmentUploaded;
export const getProjectAttachmentDownloadUrl = apiClient.getProjectAttachmentDownloadUrl;
export const archiveProjectAttachment = apiClient.archiveProjectAttachment;
export const getProjectResources = apiClient.getProjectResources;
export const getProjectResourceLinkedWorkItemPosts = apiClient.getProjectResourceLinkedWorkItemPosts;
export const getProjectResource = apiClient.getProjectResource;
export const unlockProjectResource = apiClient.unlockProjectResource;
export const createProjectResource = apiClient.createProjectResource;
export const updateProjectResource = apiClient.updateProjectResource;
export const archiveProjectResource = apiClient.archiveProjectResource;
export const resetProjectResourcePassword = apiClient.resetProjectResourcePassword;
export const getProjectResourceAttachments = apiClient.getProjectResourceAttachments;
export const createProjectResourceAttachment = apiClient.createProjectResourceAttachment;
export const getProjectResourceAttachmentUploadUrl = apiClient.getProjectResourceAttachmentUploadUrl;
export const markProjectResourceAttachmentUploaded = apiClient.markProjectResourceAttachmentUploaded;
export const getProjectResourceAttachmentDownloadUrl = apiClient.getProjectResourceAttachmentDownloadUrl;
export const getProjectResourceAttachmentPreview = apiClient.getProjectResourceAttachmentPreview;
export const deleteProjectResourceAttachment = apiClient.deleteProjectResourceAttachment;

export const search = /** @type {(query?: { q?: string, page?: number, perPage?: number }) => Promise<{ items: SearchResult[], pagination: { page: number, per_page: number, total_items: number, total_pages: number } }>} */ (apiClient.search);

export const getOwnProfile = apiClient.getOwnProfile;
export const updateOwnProfile = apiClient.updateOwnProfile;
export const updateOwnPassword = apiClient.updateOwnPassword;
export const getApiTokens = apiClient.getApiTokens;
export const createApiToken = apiClient.createApiToken;
export const updateApiToken = apiClient.updateApiToken;
export const deleteApiToken = apiClient.deleteApiToken;
export const getDeviceSessions = apiClient.getDeviceSessions;
export const revokeDeviceSession = apiClient.revokeDeviceSession;

export const updateCurrentProject = /** @type {(projectKey: string) => Promise<{ key: string, name: string }>} */ (apiClient.updateCurrentProject);

export const getWorkItems = /** @type {(query?: { itemType?: string, q?: string, status?: string, priority?: string, assigneeUsername?: string, projectKey?: string, cycleId?: number, sort?: string, page?: number, perPage?: number }) => Promise<{ items: WorkItemSummary[], pagination: { page: number, per_page: number, total_items: number, total_pages: number } }>} */ (apiClient.getWorkItems);

export const getWorkItemListView = apiClient.getWorkItemListView;
export const createWorkItem = apiClient.createWorkItem;
export const batchUpdateWorkItems = apiClient.batchUpdateWorkItems;
export const createWorkItemSavedView = apiClient.createWorkItemSavedView;
export const renameWorkItemSavedView = apiClient.renameWorkItemSavedView;
export const setDefaultWorkItemSavedView = apiClient.setDefaultWorkItemSavedView;
export const deleteWorkItemSavedView = apiClient.deleteWorkItemSavedView;

export const getWorkItem = /** @type {(itemKey: string) => Promise<WorkItemDetail>} */ (apiClient.getWorkItem);
export const getWorkItemDetailView = apiClient.getWorkItemDetailView;
export const getWorkItemResourceLibraryLink = apiClient.getWorkItemResourceLibraryLink;
export const restoreWorkItem = apiClient.restoreWorkItem;
export const closeWorkItem = apiClient.closeWorkItem;
export const updateWorkItemPrimaryPost = apiClient.updateWorkItemPrimaryPost;
export const linkWorkItemToResourceLibrary = apiClient.linkWorkItemToResourceLibrary;
export const unlinkWorkItemFromResourceLibrary = apiClient.unlinkWorkItemFromResourceLibrary;

export const getWorkItemComments = /** @type {(itemKey: string) => Promise<WorkItemComment[]>} */ (apiClient.getWorkItemComments);
export const updateWorkItemTyping = /** @type {(itemKey: string, payload: { clientId: string, active: boolean }) => Promise<void>} */ (apiClient.updateWorkItemTyping);

export const updateWorkItem = /** @type {(itemKey: string, payload: WorkItemUpdatePayload) => Promise<WorkItemDetail>} */ (apiClient.updateWorkItem);

export const handoffWorkItem = /** @type {(itemKey: string, payload: WorkItemHandoffPayload) => Promise<WorkItemDetail>} */ (apiClient.handoffWorkItem);

export const createWorkItemComment = /** @type {(itemKey: string, payload: CommentRequestPayload) => Promise<WorkItemComment>} */ (apiClient.createWorkItemComment);

export const createWorkItemCommentDraft = /** @type {(itemKey: string, payload: CommentRequestPayload) => Promise<WorkItemComment>} */ (apiClient.createWorkItemCommentDraft);

export const updateWorkItemComment = /** @type {(itemKey: string, commentId: number, payload: CommentRequestPayload) => Promise<WorkItemComment>} */ (apiClient.updateWorkItemComment);

export const publishWorkItemCommentDraft = /** @type {(itemKey: string, commentId: number, payload: CommentRequestPayload) => Promise<WorkItemComment>} */ (apiClient.publishWorkItemCommentDraft);
export const cancelWorkItemCommentDraft = /** @type {(itemKey: string, commentId: number) => Promise<WorkItemComment>} */ (apiClient.cancelWorkItemCommentDraft);

export const getWorkItemAttachments = /** @type {(itemKey: string) => Promise<Attachment[]>} */ (apiClient.getWorkItemAttachments);

export const getWorkItemAttachmentPreview = apiClient.getWorkItemAttachmentPreview;

export const createWorkItemAttachment = /** @type {(itemKey: string, payload: AttachmentCreatePayload) => Promise<Attachment>} */ (apiClient.createWorkItemAttachment);

export const getWorkItemAttachmentUploadUrl = /** @type {(itemKey: string, attachmentId: number, query?: SignedUrlOptions) => Promise<AttachmentSignedUrl>} */ (apiClient.getWorkItemAttachmentUploadUrl);

export const markWorkItemAttachmentUploaded = /** @type {(itemKey: string, attachmentId: number) => Promise<Attachment>} */ (apiClient.markWorkItemAttachmentUploaded);

export const getWorkItemAttachmentDownloadUrl = /** @type {(itemKey: string, attachmentId: number, query?: SignedUrlOptions) => Promise<AttachmentSignedUrl>} */ (apiClient.getWorkItemAttachmentDownloadUrl);

export const getWorkItemCommentAttachments = /** @type {(itemKey: string, commentId: number) => Promise<Attachment[]>} */ (apiClient.getWorkItemCommentAttachments);
// 团队聊天
export const getChatContacts = apiClient.getChatContacts;
export const getChatConversations = apiClient.getChatConversations;
export const openDirectChat = apiClient.openDirectChat;
export const createGroupChat = apiClient.createGroupChat;
export const getChatConversation = apiClient.getChatConversation;
export const renameGroupChat = apiClient.renameGroupChat;
export const addGroupChatMembers = apiClient.addGroupChatMembers;
export const removeGroupChatMember = apiClient.removeGroupChatMember;
export const transferGroupChatOwner = apiClient.transferGroupChatOwner;
export const dissolveGroupChat = apiClient.dissolveGroupChat;
export const getChatMessages = apiClient.getChatMessages;
export const sendChatMessage = apiClient.sendChatMessage;
export const recallChatMessage = apiClient.recallChatMessage;
export const markChatRead = apiClient.markChatRead;
export const createChatUpload = apiClient.createChatUpload;
export const getChatUploadUrl = apiClient.getChatUploadUrl;
export const markChatUploaded = apiClient.markChatUploaded;
export const getChatAttachmentDownloadUrl = apiClient.getChatAttachmentDownloadUrl;
export const getWorkItemCommentAttachmentsBatch = /** @type {(itemKey: string) => Promise<Record<string, Attachment[]>>} */ (apiClient.getWorkItemCommentAttachmentsBatch);

export const getWorkItemCommentAttachmentPreview = apiClient.getWorkItemCommentAttachmentPreview;
export const deleteWorkItemCommentAttachment = apiClient.deleteWorkItemCommentAttachment;
export const deleteWorkItemPrimaryPostAttachment = apiClient.deleteWorkItemPrimaryPostAttachment;

export const createWorkItemCommentAttachment = /** @type {(itemKey: string, commentId: number, payload: AttachmentCreatePayload) => Promise<Attachment>} */ (apiClient.createWorkItemCommentAttachment);

export const getWorkItemCommentAttachmentUploadUrl = /** @type {(itemKey: string, commentId: number, attachmentId: number, query?: SignedUrlOptions) => Promise<AttachmentSignedUrl>} */ (apiClient.getWorkItemCommentAttachmentUploadUrl);

export const markWorkItemCommentAttachmentUploaded = /** @type {(itemKey: string, commentId: number, attachmentId: number) => Promise<Attachment>} */ (apiClient.markWorkItemCommentAttachmentUploaded);

export const getWorkItemCommentAttachmentDownloadUrl = /** @type {(itemKey: string, commentId: number, attachmentId: number, query?: SignedUrlOptions) => Promise<AttachmentSignedUrl>} */ (apiClient.getWorkItemCommentAttachmentDownloadUrl);

export const createWorkItemDraftAttachment = /** @type {(projectKey: string, payload: AttachmentCreatePayload) => Promise<Attachment>} */ (apiClient.createWorkItemDraftAttachment);

export const getWorkItemDraftAttachmentUploadUrl = /** @type {(projectKey: string, attachmentId: number, query?: SignedUrlOptions) => Promise<AttachmentSignedUrl>} */ (apiClient.getWorkItemDraftAttachmentUploadUrl);

export const markWorkItemDraftAttachmentUploaded = /** @type {(projectKey: string, attachmentId: number) => Promise<Attachment>} */ (apiClient.markWorkItemDraftAttachmentUploaded);

export const getWorkItemDraftAttachmentDownloadUrl = /** @type {(projectKey: string, attachmentId: number, query?: SignedUrlOptions) => Promise<AttachmentSignedUrl>} */ (apiClient.getWorkItemDraftAttachmentDownloadUrl);

export const deleteWorkItemDraftAttachment = /** @type {(projectKey: string, attachmentId: number) => Promise<Attachment>} */ (apiClient.deleteWorkItemDraftAttachment);

export const getNotifications = /** @type {(query?: number | { limit?: number, filter?: string, page?: number, perPage?: number }) => Promise<NotificationFeed>} */ (apiClient.getNotifications);

export const getNotificationTarget = /** @type {(notificationId: number) => Promise<NotificationTargetPayload>} */ (apiClient.getNotificationTarget);

export const markNotificationRead = /** @type {(notificationId: number) => Promise<NotificationTargetPayload>} */ (apiClient.markNotificationRead);

export const markAllNotificationsRead = /** @type {() => Promise<{ affected: number }>} */ (apiClient.markAllNotificationsRead);

export const logout = /** @type {() => Promise<{ revoked: boolean }>} */ (apiClient.logout);

/**
 * @param {{ onEvent: (event: object) => void }} callbacks
 */
export function openTopbarEvents(callbacks) {
  return browserEvents.openTopbarEvents(callbacks);
}

export const webApi = {
  addProjectMember,
  addProjectMembers,
  archiveProjectAttachment,
  archiveProjectResource,
  resetProjectResourcePassword,
  getProjectResourceAttachments,
  createProjectResourceAttachment,
  getProjectResourceAttachmentUploadUrl,
  markProjectResourceAttachmentUploaded,
  getProjectResourceAttachmentDownloadUrl,
  getProjectResourceAttachmentPreview,
  deleteProjectResourceAttachment,
  closeProjectCycle,
  createApiToken,
  createProject,
  createProjectCycle,
  createProjectResource,
  createProjectAttachment,
  createWorkItemAttachment,
  createWorkItemComment,
  createWorkItemCommentDraft,
  publishWorkItemCommentDraft,
  cancelWorkItemCommentDraft,
  createWorkItemCommentAttachment,
  deleteApiToken,
  getApiTokens,
  getCurrentUser,
  getDeviceSessions,
  getNotificationTarget,
  getNotifications,
  getOwnProfile,
  getProject,
  getProjectAttachmentDownloadUrl,
  getProjectAttachmentPreview,
  getProjectAttachmentUploadUrl,
  getProjectAttachments,
  getProjectCycle,
  getProjectCycles,
  getProjectMembers,
  getProjectMemberCandidates,
  getTimeManagementOverview,
  getTimeManagementChanges,
  getTimeManagementMembers,
  restoreTimeManagementChange,
  getProjectTimeAllocations,
  createProjectTimeAllocation,
  updateProjectTimeAllocation,
  deleteProjectTimeAllocation,
  getProjectPersonalAnalysis,
  getProjectResource,
  getProjectResources,
  getProjectResourceLinkedWorkItemPosts,
  getProjects,
  getTopbarStatus,
  getDashboard,
  getSystemDashboard,
  getSystemPermissions,
  getSystemDatabaseStats,
  getSystemAuditLogs,
  getSystemApiDocs,
  getSystemUsersView,
  getSystemRolesView,
  getSystemStorageView,
  getSystemOpenApiView,
  createSystemApiToken,
  updateSystemApiToken,
  deleteSystemApiToken,
  getSystemReleasesView,
  updateSystemReleaseSettings,
  createSystemRelease,
  updateSystemRelease,
  verifySystemRelease,
  withdrawSystemRelease,
  createSystemReleaseAsset,
  getSystemReleaseAssetUploadUrl,
  markSystemReleaseAssetUploaded,
  getSystemReleaseAssetDownloadUrl,
  deleteSystemReleaseAsset,
  saveStorageConfig,
  probeStorageConfig,
  initializeStorageConfig,
  rollbackStorageConfig,
  createSystemRole,
  updateSystemRoleStatus,
  updateSystemRolePermissions,
  createSystemUser,
  updateSystemUserStatus,
  updateSystemUserRole,
  resetSystemUserPassword,
  assignSystemUserProjects,
  removeSystemUserProjects,
  removeSystemUserProject,
  updateSystemUserProjectRole,
  getWorkItem,
  getWorkItemDetailView,
  getWorkItemResourceLibraryLink,
  restoreWorkItem,
  closeWorkItem,
  updateWorkItemPrimaryPost,
  linkWorkItemToResourceLibrary,
  unlinkWorkItemFromResourceLibrary,
  getWorkItemAttachmentDownloadUrl,
  getWorkItemAttachmentPreview,
  getWorkItemAttachmentUploadUrl,
  getWorkItemAttachments,
  getWorkItemCommentAttachmentDownloadUrl,
  deleteWorkItemCommentAttachment,
  createWorkItemDraftAttachment,
  getWorkItemDraftAttachmentUploadUrl,
  markWorkItemDraftAttachmentUploaded,
  getWorkItemDraftAttachmentDownloadUrl,
  deleteWorkItemDraftAttachment,
  deleteWorkItemPrimaryPostAttachment,
  getWorkItemCommentAttachmentPreview,
  getWorkItemCommentAttachmentUploadUrl,
  getWorkItemCommentAttachments,
  getWorkItemCommentAttachmentsBatch,
  getChatContacts,
  getChatConversations,
  openDirectChat,
  createGroupChat,
  getChatConversation,
  renameGroupChat,
  addGroupChatMembers,
  removeGroupChatMember,
  transferGroupChatOwner,
  dissolveGroupChat,
  getChatMessages,
  sendChatMessage,
  recallChatMessage,
  markChatRead,
  createChatUpload,
  getChatUploadUrl,
  markChatUploaded,
  getChatAttachmentDownloadUrl,
  getWorkItemComments,
  updateWorkItemTyping,
  getWorkItemListView,
  getWorkItems,
  createWorkItem,
  batchUpdateWorkItems,
  createWorkItemSavedView,
  renameWorkItemSavedView,
  setDefaultWorkItemSavedView,
  deleteWorkItemSavedView,
  handoffWorkItem,
  logout,
  markAllNotificationsRead,
  markNotificationRead,
  markProjectAttachmentUploaded,
  markWorkItemAttachmentUploaded,
  markWorkItemCommentAttachmentUploaded,
  refreshCsrfToken,
  restorePendingReturnToHash,
  removeProjectMember,
  revokeDeviceSession,
  search,
  updateApiToken,
  updateCurrentProject,
  updateOwnProfile,
  updateOwnPassword,
  updateProject,
  updateProjectCycle,
  updateProjectMemberRole,
  updateProjectResource,
  unlockProjectResource,
  updateWorkItem,
  updateWorkItemComment,
};
