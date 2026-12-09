import test from 'node:test';
import assert from 'node:assert/strict';

import {
  buildHomePath,
  buildMessagesPath,
  buildProfilePath,
  buildProjectDetailPath,
  buildProjectCycleDetailPath,
  buildProjectResourceDetailPath,
  buildProjectResourceLibraryPath,
  buildProjectPersonalAnalysisPath,
  buildProjectsPath,
  buildSearchPath,
  buildSystemPath,
  buildSystemOpenApiPath,
  buildSystemApiDocsPath,
  buildSystemDatabaseStatsPath,
  buildSystemAuditPath,
  buildSystemPermissionsPath,
  buildSystemRolesPath,
  buildSystemStoragePath,
  buildSystemUsersPath,
  buildWorkItemDetailPath,
  buildWorkItemListPath,
  parseAppRoute,
  routePathForOwner,
} from '@yuance/frontend-app-core';

test('system dashboard preserves page owners', () => {
  assert.equal(buildSystemPath('web'), '/web/system');
  assert.equal(buildSystemPath('app'), '/web/app/system');
  assert.equal(parseAppRoute('/web/system').id, 'system-dashboard');
  assert.equal(parseAppRoute('/web/app/system').owner, 'app');
});

test('system users route preserves owner and pagination', () => {
  assert.equal(buildSystemUsersPath({ owner: 'web' }), '/web/system/users');
  assert.equal(buildSystemUsersPath({ owner: 'app', page: 2, perPage: 20 }), '/web/app/system/users?page=2&per_page=20');
  assert.deepEqual(parseAppRoute('/web/system/users', '?page=2&per_page=20'), {
    id: 'system-users', owner: 'web', pathname: '/web/system/users', search: '?page=2&per_page=20',
    page: 2, perPage: 20, title: '用户管理',
  });
});

test('system roles route preserves owner selection and pagination', () => {
  assert.equal(buildSystemRolesPath({ owner: 'web' }), '/web/system/roles');
  assert.equal(buildSystemRolesPath({ owner: 'app', role: 'qa lead', page: 2, perPage: 20 }), '/web/app/system/roles?role=qa+lead&page=2&per_page=20');
  assert.deepEqual(parseAppRoute('/web/system/roles', '?role=qa_lead&page=2&per_page=20'), {
    id: 'system-roles', owner: 'web', pathname: '/web/system/roles', search: '?role=qa_lead&page=2&per_page=20',
    role: 'qa_lead', page: 2, perPage: 20, title: '角色权限',
  });
  assert.deepEqual(parseAppRoute('/web/system/roles/qa_lead/permissions', '?page=2&per_page=20'), {
    id: 'system-roles', owner: 'web', pathname: '/web/system/roles/qa_lead/permissions', search: '?page=2&per_page=20',
    role: 'qa_lead', page: 2, perPage: 20, title: '角色权限',
  });
  assert.equal(parseAppRoute('/web/app/system/roles/qa%5Flead/permissions').role, 'qa_lead');
});

test('system storage route preserves owner and version pagination', () => {
  assert.equal(buildSystemStoragePath({ owner: 'web' }), '/web/system/storage');
  assert.equal(buildSystemStoragePath({ owner: 'app', page: 2, perPage: 20 }), '/web/app/system/storage?page=2&per_page=20');
  assert.deepEqual(parseAppRoute('/web/system/storage', '?page=2&per_page=20'), {
    id: 'system-storage', owner: 'web', pathname: '/web/system/storage', search: '?page=2&per_page=20',
    page: 2, perPage: 20, title: '对象存储',
  });
});

test('system OpenAPI route preserves page owners', () => {
  assert.equal(buildSystemOpenApiPath('web'), '/web/system/openapi');
  assert.equal(buildSystemOpenApiPath('app'), '/web/app/system/openapi');
  assert.deepEqual(parseAppRoute('/web/system/openapi'), {
    id: 'system-openapi', owner: 'web', pathname: '/web/system/openapi', search: '', title: '系统 OpenAPI',
  });
  assert.equal(parseAppRoute('/web/app/system/openapi').owner, 'app');
});

test('system API docs route preserves page owners', () => {
  assert.equal(buildSystemApiDocsPath('web'), '/web/system/api-docs');
  assert.equal(buildSystemApiDocsPath('app'), '/web/app/system/api-docs');
  assert.equal(parseAppRoute('/web/system/api-docs').id, 'system-api-docs');
  assert.equal(parseAppRoute('/web/app/system/api-docs').owner, 'app');
});

test('system database stats route preserves page owners', () => {
  assert.equal(buildSystemDatabaseStatsPath('web'), '/web/system/database-stats');
  assert.equal(buildSystemDatabaseStatsPath('app'), '/web/app/system/database-stats');
  assert.deepEqual(parseAppRoute('/web/system/database-stats'), {
    id: 'system-database-stats', owner: 'web', pathname: '/web/system/database-stats', search: '', title: '数据库统计',
  });
  assert.equal(parseAppRoute('/web/app/system/database-stats').owner, 'app');
});

test('system audit route preserves owner filters and pagination', () => {
  assert.equal(buildSystemAuditPath({ owner: 'web' }), '/web/system/audit');
  assert.equal(buildSystemAuditPath({ owner: 'app', actor: ' Alice ', action: 'auth.login', targetType: 'user', targetId: '7', page: 2, perPage: 20 }), '/web/app/system/audit?actor=Alice&action=auth.login&target_type=user&target_id=7&page=2&per_page=20');
  assert.deepEqual(parseAppRoute('/web/system/audit', '?actor=Alice&action=auth.login&target_type=user&target_id=7&page=2&per_page=20'), {
    id: 'system-audit', owner: 'web', pathname: '/web/system/audit', search: '?actor=Alice&action=auth.login&target_type=user&target_id=7&page=2&per_page=20',
    actor: 'Alice', action: 'auth.login', targetType: 'user', targetId: '7', page: 2, perPage: 20, title: '审计日志',
  });
});

test('system permissions route preserves owner and compact search', () => {
  assert.equal(buildSystemPermissionsPath({ owner: 'web' }), '/web/system/permissions');
  assert.equal(buildSystemPermissionsPath({ owner: 'app', q: '系统 管理' }), '/web/app/system/permissions?q=%E7%B3%BB%E7%BB%9F+%E7%AE%A1%E7%90%86');
  assert.deepEqual(parseAppRoute('/web/system/permissions', '?q=system.roles'), {
    id: 'system-permissions', owner: 'web', pathname: '/web/system/permissions', search: '?q=system.roles', q: 'system.roles', title: '权限目录',
  });
});

test('parseAppRoute recognizes browser shell home owners', () => {
  assert.deepEqual(parseAppRoute('/web', ''), {
    id: 'home',
    owner: 'web',
    pathname: '/web',
    search: '',
    title: '元策浏览器工作台',
  });

  assert.deepEqual(parseAppRoute('/web/app', ''), {
    id: 'home',
    owner: 'app',
    pathname: '/web/app',
    search: '',
    title: '元策浏览器工作台',
  });
});

test('parseAppRoute normalizes message center filters and pagination', () => {
  assert.deepEqual(
    parseAppRoute('/web/messages', '?filter=pending_discussion&page=3&per_page=20'),
    {
      id: 'messages',
      owner: 'web',
      pathname: '/web/messages',
      search: '?filter=pending_discussion&page=3&per_page=20',
      filter: 'pending',
      page: 3,
      perPage: 20,
      title: '消息中心',
    },
  );
});

test('parseAppRoute supports owner-aware project detail tabs', () => {
  assert.deepEqual(
    parseAppRoute('/web/app/projects/YCE', '?tab=members'),
    {
      id: 'project-detail',
      owner: 'app',
      pathname: '/web/app/projects/YCE',
      search: '?tab=members',
      projectKey: 'YCE',
      tab: 'members',
      title: '项目详情',
    },
  );
  assert.equal(buildProjectDetailPath({ owner: 'web', projectKey: 'YCE / 1', tab: 'members' }), '/web/projects/YCE%20%2F%201?tab=members');
  assert.equal(buildProjectDetailPath({ owner: 'app', projectKey: 'YCE', tab: 'cycles' }), '/web/app/projects/YCE?tab=cycles');
  assert.equal(buildProjectDetailPath({ owner: 'app', projectKey: 'YCE', tab: 'files' }), '/web/app/projects/YCE?tab=time');
  assert.equal(buildProjectCycleDetailPath({ owner: 'web', projectKey: 'YCE', cycleId: 7 }), '/web/projects/YCE/cycles/7');
  assert.equal(buildProjectDetailPath({ owner: 'app', projectKey: 'YCE', tab: 'resources' }), '/web/app/projects/YCE?tab=time');
  assert.deepEqual(parseAppRoute('/web/app/projects/YCE', '?tab=files'), {
    id: 'project-detail', owner: 'app', pathname: '/web/app/projects/YCE', search: '?tab=files', projectKey: 'YCE', tab: 'time', title: '项目详情',
  });
  assert.deepEqual(parseAppRoute('/web/app/projects/YCE', '?tab=resources'), {
    id: 'project-detail', owner: 'app', pathname: '/web/app/projects/YCE', search: '?tab=resources', projectKey: 'YCE', tab: 'time', title: '项目详情',
  });
  assert.equal(buildProjectResourceDetailPath({ owner: 'app', projectKey: 'YCE', resourceId: 9 }), '/web/app/projects/YCE/resources/9');
  assert.equal(buildProjectResourceLibraryPath({ owner: 'app', projectKey: 'YCE' }), '/web/app/projects/YCE/resources');
  assert.equal(buildProjectResourceLibraryPath({ owner: 'web', projectKey: 'YCE / 1' }), '/web/projects/YCE%20%2F%201/resources');
  assert.equal(buildProjectResourceDetailPath({ owner: 'app', projectKey: 'YCE', resourceId: 0 }), '/web/app/projects/YCE/resources');
  assert.equal(buildProjectPersonalAnalysisPath({ owner: 'web', projectKey: 'YCE / 1' }), '/web/projects/YCE%20%2F%201/my-analysis');
  assert.equal(buildProjectPersonalAnalysisPath({ owner: 'app' }), '/web/app/projects');
  assert.deepEqual(parseAppRoute('/web/app/projects/YCE/cycles/7', ''), {
    id: 'project-cycle-detail', owner: 'app', pathname: '/web/app/projects/YCE/cycles/7', search: '',
    projectKey: 'YCE', cycleId: 7, title: '项目周期详情',
  });
  assert.equal(buildProjectDetailPath({ owner: 'app' }), '/web/app/projects');
  assert.deepEqual(parseAppRoute('/web/app/projects/YCE/resources/9', ''), {
    id: 'project-resource-detail', owner: 'app', pathname: '/web/app/projects/YCE/resources/9', search: '', projectKey: 'YCE', resourceId: 9, title: '项目资料详情',
  });
  assert.deepEqual(parseAppRoute('/web/app/projects/YCE/resources', ''), {
    id: 'project-resource-library', owner: 'app', pathname: '/web/app/projects/YCE/resources', search: '', projectKey: 'YCE', title: '项目资料库',
  });
  assert.deepEqual(parseAppRoute('/web/projects/YCE/resources', ''), {
    id: 'project-resource-library', owner: 'web', pathname: '/web/projects/YCE/resources', search: '', projectKey: 'YCE', title: '项目资料库',
  });
  assert.deepEqual(parseAppRoute('/web/app/projects/YCE/my-analysis', ''), {
    id: 'project-personal-analysis', owner: 'app', pathname: '/web/app/projects/YCE/my-analysis', search: '', projectKey: 'YCE', title: '个人项目分析',
  });
  assert.deepEqual(parseAppRoute('/web/projects/YCE%20%2F%201/my-analysis', ''), {
    id: 'project-personal-analysis', owner: 'web', pathname: '/web/projects/YCE%20%2F%201/my-analysis', search: '', projectKey: 'YCE / 1', title: '个人项目分析',
  });
});

test('parseAppRoute supports projects route and owner-aware builders', () => {
  assert.deepEqual(
    parseAppRoute('/web/app/projects', '?status=on_hold&page=2&per_page=20'),
    {
      id: 'projects',
      owner: 'app',
      pathname: '/web/app/projects',
      search: '?status=on_hold&page=2&per_page=20',
      status: 'on_hold',
      q: '',
      page: 2,
      perPage: 20,
      title: '项目列表',
    },
  );
  assert.equal(
    buildProjectsPath({ owner: 'app', status: 'on_hold', page: 2, perPage: 20 }),
    '/web/app/projects?status=on_hold&page=2&per_page=20',
  );
  assert.equal(
    buildProjectsPath({ owner: 'app', status: 'in_progress', q: '交付 运维台' }),
    '/web/app/projects?status=in_progress&q=%E4%BA%A4%E4%BB%98+%E8%BF%90%E7%BB%B4%E5%8F%B0',
  );
  assert.equal(
    parseAppRoute('/web/app/projects', '?q=%E4%BA%A4%E4%BB%98').q,
    '交付',
  );
  assert.equal(
    buildWorkItemListPath(parseAppRoute('/web/bugs', '?status=pending&assignee_username=admin&project_key=YCE')),
    '/web/bugs?status=pending&assignee_username=admin&project_key=YCE',
  );
});

test('parseAppRoute supports work item list filters and detail routes', () => {
  assert.deepEqual(
    parseAppRoute('/web/app/tasks', '?q=%E6%A8%A1%E5%9E%8B&status=in_progress&priority=p0&assignee_username=admin&reporter_username=chen_li&cycle_id=7&sort=due_date_asc&page=2&per_page=20'),
    {
      id: 'tasks',
      owner: 'app',
      pathname: '/web/app/tasks',
      search: '?q=%E6%A8%A1%E5%9E%8B&status=in_progress&priority=p0&assignee_username=admin&reporter_username=chen_li&cycle_id=7&sort=due_date_asc&page=2&per_page=20',
      itemType: 'task',
      q: '模型',
      status: 'in_progress',
      priority: 'P0',
      assigneeUsername: 'admin',
      reporterUsername: 'chen_li',
      projectKey: '',
      cycleId: 7,
      sort: 'due_date_asc',
      page: 2,
      perPage: 20,
      title: '任务列表',
    },
  );
  assert.equal(
    buildWorkItemListPath({ owner: 'web', itemType: 'bug', status: 'pending', assigneeUsername: 'admin', reporterUsername: 'chen_li', projectKey: 'YCE', cycleId: 7, sort: 'priority_desc' }),
    '/web/bugs?status=pending&assignee_username=admin&reporter_username=chen_li&project_key=YCE&cycle_id=7&sort=priority_desc',
  );
  assert.deepEqual(
    parseAppRoute('/web/app/work-items/YCE-TASK-2', ''),
    {
      id: 'work-item-detail',
      owner: 'app',
      pathname: '/web/app/work-items/YCE-TASK-2',
      search: '',
      itemKey: 'YCE-TASK-2',
      commentId: null,
      title: '工作项详情',
    },
  );
  assert.equal(
    buildWorkItemListPath({ owner: 'app', itemType: 'task', q: '模型', status: 'in_progress', priority: 'p0', assigneeUsername: 'admin', page: 2, perPage: 20 }),
    '/web/app/tasks?q=%E6%A8%A1%E5%9E%8B&status=in_progress&priority=P0&assignee_username=admin&page=2&per_page=20',
  );
  assert.equal(
    buildWorkItemDetailPath({ owner: 'app', itemKey: 'YCE-TASK-2', commentId: 42 }),
    '/web/app/work-items/YCE-TASK-2#comment-42',
  );
  assert.deepEqual(
    parseAppRoute('/web/app/work-items/YCE-TASK-2', '', '#comment-42'),
    {
      id: 'work-item-detail', owner: 'app', pathname: '/web/app/work-items/YCE-TASK-2', search: '',
      itemKey: 'YCE-TASK-2', commentId: 42, title: '工作项详情',
    },
  );
  assert.equal(parseAppRoute('/web/app/work-items/YCE-TASK-2', '', '#comment-invalid').commentId, null);
});

test('buildMessagesPath keeps owner-specific base path and compact query', () => {
  assert.equal(buildHomePath('web'), '/web');
  assert.equal(buildHomePath('app'), '/web/app');
  assert.equal(buildMessagesPath({ owner: 'app' }), '/web/app/messages');
  assert.equal(
    buildMessagesPath({ owner: 'web', filter: 'unread', page: 2, perPage: 20 }),
    '/web/messages?filter=unread&page=2&per_page=20',
  );
});

test('buildWorkItemDetailPath falls back to task list when item key is empty', () => {
  assert.equal(buildWorkItemDetailPath({ owner: 'app', itemKey: '' }), '/web/app/tasks');
});

test('profile and search builders preserve the route owner and normalize query values', () => {
  assert.equal(buildProfilePath('web'), '/web/me');
  assert.equal(buildProfilePath('app'), '/web/app/me');
  assert.equal(buildSearchPath({ owner: 'app' }), '/web/app/search');
  assert.equal(
    buildSearchPath({ owner: 'web', q: '  登录失败  ', page: 2, perPage: 20 }),
    '/web/search?q=%E7%99%BB%E5%BD%95%E5%A4%B1%E8%B4%A5&page=2&per_page=20',
  );
  assert.equal(
    buildSearchPath({ owner: 'app', page: 0, perPage: -1 }),
    '/web/app/search',
  );
});

test('search route parser and result targets preserve owner semantics', () => {
  assert.deepEqual(parseAppRoute('/web/app/search', '?q=%E7%99%BB%E5%BD%95&page=2&per_page=20'), {
    id: 'search',
    owner: 'app',
    pathname: '/web/app/search',
    search: '?q=%E7%99%BB%E5%BD%95&page=2&per_page=20',
    q: '登录',
    page: 2,
    perPage: 20,
    title: '全局搜索',
  });
  assert.equal(routePathForOwner('/web/work-items/YCE-TASK-2#comment-7', 'app'), '/web/app/work-items/YCE-TASK-2#comment-7');
  assert.equal(routePathForOwner('/web/projects/YCE?tab=members', 'web'), '/web/projects/YCE?tab=members');
  assert.equal(routePathForOwner('https://evil.example/web/projects/YCE', 'app'), '/web/app');
  assert.equal(routePathForOwner('/web/app/projects', 'app'), '/web/app');
});

test('profile route parser preserves page owners', () => {
  assert.deepEqual(parseAppRoute('/web/app/me', ''), {
    id: 'profile', owner: 'app', pathname: '/web/app/me', search: '', title: '个人中心',
  });
  assert.deepEqual(parseAppRoute('/web/me', ''), {
    id: 'profile', owner: 'web', pathname: '/web/me', search: '', title: '个人中心',
  });
});

test('聊天路由解析会话编号，并优先于消息中心路由', async () => {
  const { buildChatPath, parseAppRoute } = await import('../src/routes.js');
  assert.equal(buildChatPath(), '/web/app/messages/chat');
  assert.equal(buildChatPath({ conversationId: 12 }), '/web/app/messages/chat/12');
  const list = parseAppRoute('/web/app/messages/chat', '');
  assert.equal(list.id, 'chat');
  assert.equal(list.conversationId, 0);
  const detail = parseAppRoute('/web/app/messages/chat/12', '');
  assert.equal(detail.id, 'chat');
  assert.equal(detail.conversationId, 12);
  assert.equal(parseAppRoute('/web/app/messages', '').id, 'messages');
});
