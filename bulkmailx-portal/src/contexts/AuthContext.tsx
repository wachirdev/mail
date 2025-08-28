'use client';

import React, { createContext, useContext, useEffect, useState, ReactNode } from 'react';
import { User, Organization, AuthResponse } from '@/types';
import { auth } from '@/utils/api';
import { ApiError } from '@/utils/api';

interface AuthContextType {
  user: User | null;
  organization: Organization | null;
  isLoading: boolean;
  isAuthenticated: boolean;
  login: (email: string, password: string) => Promise<void>;
  register: (userData: {
    email: string;
    password: string;
    first_name?: string;
    last_name?: string;
    organization_id?: string;
  }) => Promise<void>;
  logout: () => Promise<void>;
  refreshUser: () => Promise<void>;
}

const AuthContext = createContext<AuthContextType | undefined>(undefined);

interface AuthProviderProps {
  children: ReactNode;
}

export function AuthProvider({ children }: AuthProviderProps) {
  const [user, setUser] = useState<User | null>(null);
  const [organization, setOrganization] = useState<Organization | null>(null);
  const [isLoading, setIsLoading] = useState(true);

  const isAuthenticated = !!user && !!organization;

  const login = async (email: string, password: string) => {
    try {
      setIsLoading(true);
      const response = await auth.login({ email, password });

      if (response.data) {
        const { token, user: userData, organization: orgData } = response.data;

        // Store token in both localStorage and cookies
        localStorage.setItem('auth_token', token);
        document.cookie = `auth_token=${token}; path=/; max-age=86400; samesite=strict`;

        // Set user and organization state
        setUser(userData);
        setOrganization(orgData);
      }
    } catch (error) {
      if (error instanceof ApiError) {
        throw new Error(error.message);
      }
      throw new Error('Login failed');
    } finally {
      setIsLoading(false);
    }
  };

  const register = async (userData: {
    email: string;
    password: string;
    first_name?: string;
    last_name?: string;
    organization_id?: string;
  }) => {
    try {
      setIsLoading(true);
      const response = await auth.register(userData);

      if (response.data) {
        // Registration successful - user can now login
        // Note: Registration might not automatically log the user in
        // depending on your backend implementation
      }
    } catch (error) {
      if (error instanceof ApiError) {
        throw new Error(error.message);
      }
      throw new Error('Registration failed');
    } finally {
      setIsLoading(false);
    }
  };

  const logout = async () => {
    try {
      await auth.logout();
    } catch (error) {
      // Even if logout fails on server, we should clear local state
      console.warn('Logout request failed:', error);
    } finally {
      // Clear local state regardless of server response
      localStorage.removeItem('auth_token');
      document.cookie = 'auth_token=; path=/; expires=Thu, 01 Jan 1970 00:00:00 GMT';
      setUser(null);
      setOrganization(null);
    }
  };

  const refreshUser = async () => {
    try {
      const token = localStorage.getItem('auth_token');
      if (!token) {
        setIsLoading(false);
        return;
      }

      const response = await auth.me();
      if (response.data) {
        const { user: userData, organization: orgData } = response.data;
        setUser(userData);
        setOrganization(orgData);
      }
    } catch (error) {
      // If token is invalid, clear it
      localStorage.removeItem('auth_token');
      setUser(null);
      setOrganization(null);
    } finally {
      setIsLoading(false);
    }
  };

  useEffect(() => {
    refreshUser();
  }, []);

  const value: AuthContextType = {
    user,
    organization,
    isLoading,
    isAuthenticated,
    login,
    register,
    logout,
    refreshUser,
  };

  return (
    <AuthContext.Provider value={value}>
      {children}
    </AuthContext.Provider>
  );
}

export function useAuth() {
  const context = useContext(AuthContext);
  if (context === undefined) {
    throw new Error('useAuth must be used within an AuthProvider');
  }
  return context;
}
