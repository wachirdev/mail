'use client';

import React, { useEffect, useState } from 'react';
import Link from 'next/link';
import { Card, CardContent, CardHeader, CardFooter } from '@/components/ui/Card';
import { Button } from '@/components/ui/Button';
import { DashboardLayout } from '@/components/dashboard/DashboardLayout';
import { useAuth } from '@/contexts/AuthContext';
import { templates } from '@/utils/api';
import {
  PlusIcon,
  DocumentIcon,
  PencilIcon,
  EyeIcon,
  StarIcon,
  DocumentDuplicateIcon,
} from '@heroicons/react/24/outline';
import type { Template } from '@/types';

export default function TemplatesPage() {
  const { organization } = useAuth();
  const [templatesData, setTemplatesData] = useState<Template[]>([]);
  const [isLoading, setIsLoading] = useState(true);

  useEffect(() => {
    fetchTemplates();
  }, []);

  const fetchTemplates = async () => {
    try {
      setIsLoading(true);
      const response = await templates.list();
      if (response.data) {
        setTemplatesData(response.data.templates || []);
      }
    } catch (error) {
      console.error('Failed to fetch templates:', error);
      // For now, use placeholder data
      setTemplatesData([
        {
          id: '1',
          name: 'Welcome Email',
          html_content: '<h1>Welcome!</h1><p>Thank you for joining us.</p>',
          text_content: 'Welcome! Thank you for joining us.',
          category: 'onboarding',
          is_default: false,
          is_locked: false,
          created_by: 'user1',
          created_at: new Date().toISOString(),
          updated_at: new Date().toISOString(),
        },
        {
          id: '2',
          name: 'Newsletter Template',
          html_content: '<h1>Monthly Newsletter</h1><p>Here\'s what\'s new...</p>',
          text_content: 'Monthly Newsletter - Here\'s what\'s new...',
          category: 'newsletter',
          is_default: true,
          is_locked: false,
          created_by: 'user1',
          created_at: new Date().toISOString(),
          updated_at: new Date().toISOString(),
        },
        {
          id: '3',
          name: 'Promotional Email',
          html_content: '<h1>Special Offer!</h1><p>Don\'t miss out...</p>',
          text_content: 'Special Offer! Don\'t miss out...',
          category: 'promotional',
          is_default: false,
          is_locked: false,
          created_by: 'user1',
          created_at: new Date().toISOString(),
          updated_at: new Date().toISOString(),
        },
      ]);
    } finally {
      setIsLoading(false);
    }
  };

  const getCategoryColor = (category: string) => {
    switch (category) {
      case 'onboarding':
        return 'bg-blue-100 text-blue-800';
      case 'newsletter':
        return 'bg-green-100 text-green-800';
      case 'promotional':
        return 'bg-purple-100 text-purple-800';
      case 'transactional':
        return 'bg-orange-100 text-orange-800';
      default:
        return 'bg-gray-100 text-gray-800';
    }
  };

  if (!organization) {
    return (
      <div className="min-h-screen flex items-center justify-center">
        <div className="text-center">
          <h2 className="text-2xl font-bold text-gray-900 mb-4">Organization Required</h2>
          <p className="text-gray-600">You need to be part of an organization to manage templates.</p>
        </div>
      </div>
    );
  }

  return (
    <DashboardLayout>
      <div className="space-y-6">
        {/* Header */}
        <div className="flex justify-between items-center">
          <div>
            <h1 className="text-2xl font-bold text-gray-900">Email Templates</h1>
            <p className="text-gray-600 mt-1">
              Create and manage reusable email templates
            </p>
          </div>
          <Link href="/dashboard/templates/new">
            <Button size="lg">
              <PlusIcon className="h-5 w-5 mr-2" />
              New Template
            </Button>
          </Link>
        </div>

        {/* Stats Cards */}
        <div className="grid grid-cols-1 md:grid-cols-4 gap-6">
          <Card>
            <CardContent className="p-6">
              <div className="flex items-center">
                <DocumentIcon className="h-8 w-8 text-blue-600" />
                <div className="ml-4">
                  <p className="text-sm font-medium text-gray-600">Total Templates</p>
                  <p className="text-2xl font-bold text-gray-900">{templatesData.length}</p>
                </div>
              </div>
            </CardContent>
          </Card>

          <Card>
            <CardContent className="p-6">
              <div className="flex items-center">
                <StarIcon className="h-8 w-8 text-yellow-600" />
                <div className="ml-4">
                  <p className="text-sm font-medium text-gray-600">Default Templates</p>
                  <p className="text-2xl font-bold text-gray-900">
                    {templatesData.filter(t => t.is_default).length}
                  </p>
                </div>
              </div>
            </CardContent>
          </Card>

          <Card>
            <CardContent className="p-6">
              <div className="flex items-center">
                <DocumentDuplicateIcon className="h-8 w-8 text-green-600" />
                <div className="ml-4">
                  <p className="text-sm font-medium text-gray-600">Categories</p>
                  <p className="text-2xl font-bold text-gray-900">
                    {new Set(templatesData.map(t => t.category)).size}
                  </p>
                </div>
              </div>
            </CardContent>
          </Card>

          <Card>
            <CardContent className="p-6">
              <div className="flex items-center">
                <EyeIcon className="h-8 w-8 text-purple-600" />
                <div className="ml-4">
                  <p className="text-sm font-medium text-gray-600">This Month</p>
                  <p className="text-2xl font-bold text-gray-900">
                    {templatesData.filter(t => {
                      const createdDate = new Date(t.created_at);
                      const now = new Date();
                      return createdDate.getMonth() === now.getMonth() &&
                             createdDate.getFullYear() === now.getFullYear();
                    }).length}
                  </p>
                </div>
              </div>
            </CardContent>
          </Card>
        </div>

        {/* Templates Grid */}
        <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-6">
          {isLoading ? (
            // Loading skeletons
            Array.from({ length: 6 }).map((_, index) => (
              <Card key={index}>
                <CardHeader>
                  <div className="animate-pulse">
                    <div className="h-4 bg-gray-200 rounded w-3/4 mb-2"></div>
                    <div className="h-3 bg-gray-200 rounded w-1/2"></div>
                  </div>
                </CardHeader>
                <CardContent>
                  <div className="animate-pulse">
                    <div className="h-20 bg-gray-200 rounded mb-4"></div>
                    <div className="flex space-x-2">
                      <div className="h-6 bg-gray-200 rounded w-16"></div>
                      <div className="h-6 bg-gray-200 rounded w-20"></div>
                    </div>
                  </div>
                </CardContent>
              </Card>
            ))
          ) : templatesData.length === 0 ? (
            <div className="col-span-full">
              <Card>
                <CardContent className="text-center py-12">
                  <DocumentIcon className="mx-auto h-12 w-12 text-gray-400" />
                  <h3 className="mt-2 text-sm font-medium text-gray-900">No templates</h3>
                  <p className="mt-1 text-sm text-gray-500">
                    Get started by creating your first email template.
                  </p>
                  <div className="mt-6">
                    <Link href="/dashboard/templates/new">
                      <Button>
                        <PlusIcon className="h-4 w-4 mr-2" />
                        Create Template
                      </Button>
                    </Link>
                  </div>
                </CardContent>
              </Card>
            </div>
          ) : (
            templatesData.map((template) => (
              <Card key={template.id} className="hover:shadow-lg transition-shadow">
                <CardHeader>
                  <div className="flex items-start justify-between">
                    <div>
                      <h3 className="text-lg font-medium text-gray-900 flex items-center">
                        {template.name}
                        {template.is_default && (
                          <StarIcon className="h-4 w-4 text-yellow-500 ml-2" />
                        )}
                      </h3>
                      <p className="text-sm text-gray-500 mt-1">
                        {template.category.charAt(0).toUpperCase() + template.category.slice(1)}
                      </p>
                    </div>
                    <span className={`inline-flex items-center px-2 py-1 rounded-full text-xs font-medium ${getCategoryColor(template.category)}`}>
                      {template.category}
                    </span>
                  </div>
                </CardHeader>

                <CardContent>
                  <div className="bg-gray-50 rounded-lg p-3 mb-4">
                    <div
                      className="text-sm text-gray-700 line-clamp-3"
                      dangerouslySetInnerHTML={{
                        __html: template.html_content.length > 100
                          ? template.html_content.substring(0, 100) + '...'
                          : template.html_content
                      }}
                    />
                  </div>

                  <div className="flex items-center justify-between text-xs text-gray-500">
                    <span>Created {new Date(template.created_at).toLocaleDateString()}</span>
                    {template.is_locked && (
                      <span className="text-orange-600 font-medium">Locked</span>
                    )}
                  </div>
                </CardContent>

                <CardFooter>
                  <div className="flex space-x-2 w-full">
                    <Button variant="outline" size="sm" className="flex-1">
                      <EyeIcon className="h-4 w-4 mr-1" />
                      Preview
                    </Button>
                    <Button variant="outline" size="sm" className="flex-1">
                      <PencilIcon className="h-4 w-4 mr-1" />
                      Edit
                    </Button>
                  </div>
                </CardFooter>
              </Card>
            ))
          )}
        </div>
      </div>
    </DashboardLayout>
  );
}
