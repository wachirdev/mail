import { ApiResponse } from '@/types';
import { config } from './config';

class ApiError extends Error {
  constructor(
    message: string,
    public status: number,
    public data?: any
  ) {
    super(message);
    this.name = 'ApiError';
  }
}

class ApiClient {
  private baseUrl: string;

  constructor(baseUrl: string) {
    this.baseUrl = baseUrl;
  }

  private getAuthToken(): string | null {
    if (typeof window !== 'undefined') {
      // Try localStorage first, then cookies for SSR compatibility
      return localStorage.getItem('auth_token') || this.getCookie('auth_token');
    }
    return null;
  }

  private getCookie(name: string): string | null {
    if (typeof document === 'undefined') return null;

    const value = `; ${document.cookie}`;
    const parts = value.split(`; ${name}=`);

    if (parts.length === 2) {
      return parts.pop()?.split(';').shift() || null;
    }

    return null;
  }

  private getHeaders(includeAuth: boolean = true): HeadersInit {
    const headers: HeadersInit = {
      'Content-Type': 'application/json',
    };

    if (includeAuth) {
      const token = this.getAuthToken();
      if (token) {
        headers['Authorization'] = `Bearer ${token}`;
      }
    }

    return headers;
  }

  private async handleResponse<T>(response: Response): Promise<T> {
    const data = await response.json();

    if (!response.ok) {
      throw new ApiError(
        data.error || data.message || 'An error occurred',
        response.status,
        data
      );
    }

    return data;
  }

  async get<T>(endpoint: string, includeAuth: boolean = true): Promise<ApiResponse<T>> {
    const response = await fetch(`${this.baseUrl}${endpoint}`, {
      method: 'GET',
      headers: this.getHeaders(includeAuth),
    });

    return this.handleResponse<ApiResponse<T>>(response);
  }

  async post<T>(
    endpoint: string,
    data?: any,
    includeAuth: boolean = true
  ): Promise<ApiResponse<T>> {
    const response = await fetch(`${this.baseUrl}${endpoint}`, {
      method: 'POST',
      headers: this.getHeaders(includeAuth),
      body: data ? JSON.stringify(data) : undefined,
    });

    return this.handleResponse<ApiResponse<T>>(response);
  }

  async put<T>(
    endpoint: string,
    data?: any,
    includeAuth: boolean = true
  ): Promise<ApiResponse<T>> {
    const response = await fetch(`${this.baseUrl}${endpoint}`, {
      method: 'PUT',
      headers: this.getHeaders(includeAuth),
      body: data ? JSON.stringify(data) : undefined,
    });

    return this.handleResponse<ApiResponse<T>>(response);
  }

  async delete<T>(endpoint: string, includeAuth: boolean = true): Promise<ApiResponse<T>> {
    const response = await fetch(`${this.baseUrl}${endpoint}`, {
      method: 'DELETE',
      headers: this.getHeaders(includeAuth),
    });

    return this.handleResponse<ApiResponse<T>>(response);
  }
}

// Create and export the API client instance
export const apiClient = new ApiClient(config.apiBaseUrl);

// Export the ApiError class for error handling
export { ApiError };

// Helper functions for common API operations
export const auth = {
  async login(credentials: { email: string; password: string }) {
    return apiClient.post<{
      token: string;
      user: any;
      organization: any;
      expires_at: string;
    }>('/auth/login', credentials, false);
  },

  async register(userData: {
    email: string;
    password: string;
    first_name?: string;
    last_name?: string;
    organization_id?: string;
  }) {
    return apiClient.post<{ user: any }>('/auth/register', userData, false);
  },

  async me() {
    return apiClient.get<{ user: any; organization: any; permissions: any }>('/auth/me');
  },

  async logout() {
    return apiClient.post<{ message: string }>('/auth/logout');
  },
};

export const campaigns = {
  async list(page: number = 1, perPage: number = 20, status?: string) {
    const queryParams = new URLSearchParams({
      page: page.toString(),
      per_page: perPage.toString(),
    });
    if (status) {
      queryParams.append('status', status);
    }

    const response = await apiClient.get<{
      campaigns: any[];
      pagination: { page: number; per_page: number; total: number; total_pages: number };
    }>(`/campaigns?${queryParams.toString()}`);

    // Transform response to match expected format
    return {
      ...response,
      data: {
        data: response.data?.campaigns || [],
        meta: response.data?.pagination || { page: 1, per_page: 20, total: 0, total_pages: 0 }
      }
    };
  },

  async create(campaignData: any) {
    return apiClient.post<{ campaign: any }>('/campaigns', campaignData);
  },

  async get(id: string) {
    return apiClient.get<{ campaign: any }>(`/campaigns/${id}`);
  },

  async update(id: string, campaignData: any) {
    return apiClient.put<{ campaign: any }>(`/campaigns/${id}`, campaignData);
  },

  async delete(id: string) {
    return apiClient.delete<{ message: string }>(`/campaigns/${id}`);
  },

  async send(id: string) {
    return apiClient.post<{ message: string }>(`/campaigns/${id}/send`);
  },
};

export const contacts = {
  async list(page: number = 1, perPage: number = 20) {
    return apiClient.get<{
      data: any[];
      meta: { page: number; per_page: number; total: number; total_pages: number };
    }>(`/contacts?page=${page}&per_page=${perPage}`);
  },

  async create(contactData: any) {
    return apiClient.post<{ contact: any }>('/contacts', contactData);
  },

  async get(id: string) {
    return apiClient.get<{ contact: any }>(`/contacts/${id}`);
  },

  async update(id: string, contactData: any) {
    return apiClient.put<{ contact: any }>(`/contacts/${id}`, contactData);
  },

  async delete(id: string) {
    return apiClient.delete<{ message: string }>(`/contacts/${id}`);
  },
};

export const templates = {
  async list() {
    return apiClient.get<{ templates: any[] }>('/templates');
  },

  async create(templateData: any) {
    return apiClient.post<{ template: any }>('/templates', templateData);
  },

  async get(id: string) {
    return apiClient.get<{ template: any }>(`/templates/${id}`);
  },

  async update(id: string, templateData: any) {
    return apiClient.put<{ template: any }>(`/templates/${id}`, templateData);
  },

  async delete(id: string) {
    return apiClient.delete<{ message: string }>(`/templates/${id}`);
  },
};

export const analytics = {
  async campaign(id: string) {
    return apiClient.get<{ analytics: any }>(`/analytics/campaigns/${id}`);
  },

  async overview() {
    return apiClient.get<{ overview: any }>('/analytics/overview');
  },
};
