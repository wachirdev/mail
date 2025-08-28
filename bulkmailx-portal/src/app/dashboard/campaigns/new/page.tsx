'use client';

import React, { useState, useEffect } from 'react';
import { useRouter } from 'next/navigation';
import { Card, CardContent, CardHeader, CardFooter } from '@/components/ui/Card';
import { Button } from '@/components/ui/Button';
import { DashboardLayout } from '@/components/dashboard/DashboardLayout';
import { useAuth } from '@/contexts/AuthContext';
import { campaigns, templates } from '@/utils/api';
import {
  ArrowLeftIcon,
  EyeIcon,
  PaperAirplaneIcon,
  ClockIcon,
  DocumentIcon,
} from '@heroicons/react/24/outline';
import type { Template, ContactList } from '@/types';

export default function NewCampaignPage() {
  const { organization } = useAuth();
  const router = useRouter();
  const [isLoading, setIsLoading] = useState(false);
  const [templatesData, setTemplatesData] = useState<Template[]>([]);
  const [contactLists, setContactLists] = useState<ContactList[]>([]);
  const [selectedTemplate, setSelectedTemplate] = useState<string>('');
  const [showPreview, setShowPreview] = useState(false);

  const [formData, setFormData] = useState({
    name: '',
    subject: '',
    from_name: organization?.name || '',
    from_email: `noreply@${organization?.domain || 'example.com'}`,
    html_content: '',
    text_content: '',
    contact_list_ids: [] as string[],
    scheduled_at: '',
    is_draft: true,
  });

  useEffect(() => {
    fetchTemplates();
    fetchContactLists();
  }, []);

  const fetchTemplates = async () => {
    try {
      const response = await templates.list();
      if (response.data) {
        setTemplatesData(response.data.templates || []);
      }
    } catch (error) {
      console.error('Failed to fetch templates:', error);
    }
  };

  const fetchContactLists = async () => {
    try {
      // TODO: Implement contact lists API
      // For now, use placeholder data
      setContactLists([
        { id: '1', name: 'All Contacts', description: 'Complete contact list', contact_count: 15420, created_at: '', updated_at: '' },
        { id: '2', name: 'Newsletter Subscribers', description: 'Users who subscribed to newsletter', contact_count: 8920, created_at: '', updated_at: '' },
        { id: '3', name: 'VIP Customers', description: 'High-value customers', contact_count: 2340, created_at: '', updated_at: '' },
      ]);
    } catch (error) {
      console.error('Failed to fetch contact lists:', error);
    }
  };

  const handleTemplateSelect = (templateId: string) => {
    const template = templatesData.find(t => t.id === templateId);
    if (template) {
      setFormData(prev => ({
        ...prev,
        html_content: template.html_content,
        text_content: template.text_content || '',
        subject: prev.subject || `Campaign - ${template.name}`,
      }));
    }
    setSelectedTemplate(templateId);
  };

  const handleInputChange = (e: React.ChangeEvent<HTMLInputElement | HTMLTextAreaElement | HTMLSelectElement>) => {
    const { name, value } = e.target;
    setFormData(prev => ({ ...prev, [name]: value }));
  };

  const handleContactListChange = (listId: string, checked: boolean) => {
    setFormData(prev => ({
      ...prev,
      contact_list_ids: checked
        ? [...prev.contact_list_ids, listId]
        : prev.contact_list_ids.filter(id => id !== listId)
    }));
  };

  const handleSubmit = async (e: React.FormEvent, isDraft: boolean = false) => {
    e.preventDefault();
    setIsLoading(true);

    try {
      const campaignData = {
        ...formData,
        is_draft: isDraft,
        status: isDraft ? 'draft' : 'scheduled',
      };

      const response = await campaigns.create(campaignData);
      if (response.data) {
        router.push('/dashboard/campaigns');
      }
    } catch (error) {
      console.error('Failed to create campaign:', error);
    } finally {
      setIsLoading(false);
    }
  };

  if (!organization) {
    return (
      <div className="min-h-screen flex items-center justify-center">
        <div className="text-center">
          <h2 className="text-2xl font-bold text-gray-900 mb-4">Organization Required</h2>
          <p className="text-gray-600">You need to be part of an organization to create campaigns.</p>
        </div>
      </div>
    );
  }

  return (
    <DashboardLayout>
      <div className="space-y-6">
        {/* Header */}
        <div className="flex items-center justify-between">
          <div className="flex items-center space-x-4">
            <Button
              variant="ghost"
              onClick={() => router.back()}
            >
              <ArrowLeftIcon className="h-5 w-5 mr-2" />
              Back
            </Button>
            <div>
              <h1 className="text-2xl font-bold text-gray-900">Create New Campaign</h1>
              <p className="text-gray-600">Design and schedule your email campaign</p>
            </div>
          </div>
          <div className="flex space-x-2">
            <Button
              variant="outline"
              onClick={() => setShowPreview(!showPreview)}
            >
              <EyeIcon className="h-4 w-4 mr-2" />
              Preview
            </Button>
            <Button
              variant="outline"
              onClick={(e) => handleSubmit(e, true)}
              isLoading={isLoading}
            >
              Save Draft
            </Button>
            <Button
              onClick={(e) => handleSubmit(e, false)}
              isLoading={isLoading}
            >
              <PaperAirplaneIcon className="h-4 w-4 mr-2" />
              Schedule Campaign
            </Button>
          </div>
        </div>

        <div className="grid grid-cols-1 lg:grid-cols-3 gap-6">
          {/* Main Form */}
          <div className="lg:col-span-2 space-y-6">
            {/* Basic Information */}
            <Card>
              <CardHeader>
                <h3 className="text-lg font-medium text-gray-900">Campaign Details</h3>
              </CardHeader>
              <CardContent className="space-y-4">
                <div>
                  <label htmlFor="name" className="block text-sm font-medium text-gray-700">
                    Campaign Name
                  </label>
                  <input
                    type="text"
                    id="name"
                    name="name"
                    value={formData.name}
                    onChange={handleInputChange}
                    className="mt-1 block w-full border-gray-300 rounded-md shadow-sm focus:ring-blue-500 focus:border-blue-500 sm:text-sm"
                    placeholder="Enter campaign name"
                    required
                  />
                </div>

                <div>
                  <label htmlFor="subject" className="block text-sm font-medium text-gray-700">
                    Email Subject
                  </label>
                  <input
                    type="text"
                    id="subject"
                    name="subject"
                    value={formData.subject}
                    onChange={handleInputChange}
                    className="mt-1 block w-full border-gray-300 rounded-md shadow-sm focus:ring-blue-500 focus:border-blue-500 sm:text-sm"
                    placeholder="Enter email subject line"
                    required
                  />
                </div>

                <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
                  <div>
                    <label htmlFor="from_name" className="block text-sm font-medium text-gray-700">
                      From Name
                    </label>
                    <input
                      type="text"
                      id="from_name"
                      name="from_name"
                      value={formData.from_name}
                      onChange={handleInputChange}
                      className="mt-1 block w-full border-gray-300 rounded-md shadow-sm focus:ring-blue-500 focus:border-blue-500 sm:text-sm"
                      required
                    />
                  </div>

                  <div>
                    <label htmlFor="from_email" className="block text-sm font-medium text-gray-700">
                      From Email
                    </label>
                    <input
                      type="email"
                      id="from_email"
                      name="from_email"
                      value={formData.from_email}
                      onChange={handleInputChange}
                      className="mt-1 block w-full border-gray-300 rounded-md shadow-sm focus:ring-blue-500 focus:border-blue-500 sm:text-sm"
                      required
                    />
                  </div>
                </div>
              </CardContent>
            </Card>

            {/* Content */}
            <Card>
              <CardHeader>
                <h3 className="text-lg font-medium text-gray-900">Email Content</h3>
              </CardHeader>
              <CardContent className="space-y-4">
                {/* Template Selection */}
                <div>
                  <label className="block text-sm font-medium text-gray-700 mb-2">
                    Start with a Template (Optional)
                  </label>
                  <select
                    value={selectedTemplate}
                    onChange={(e) => handleTemplateSelect(e.target.value)}
                    className="block w-full border-gray-300 rounded-md shadow-sm focus:ring-blue-500 focus:border-blue-500 sm:text-sm"
                  >
                    <option value="">Select a template...</option>
                    {templatesData.map((template) => (
                      <option key={template.id} value={template.id}>
                        {template.name} - {template.category}
                      </option>
                    ))}
                  </select>
                </div>

                {/* HTML Content */}
                <div>
                  <label htmlFor="html_content" className="block text-sm font-medium text-gray-700">
                    HTML Content
                  </label>
                  <textarea
                    id="html_content"
                    name="html_content"
                    rows={20}
                    value={formData.html_content}
                    onChange={handleInputChange}
                    className="mt-1 block w-full border-gray-300 rounded-md shadow-sm focus:ring-blue-500 focus:border-blue-500 sm:text-sm font-mono text-xs"
                    placeholder="<h1>Hello World</h1><p>This is your email content...</p>"
                    required
                  />
                </div>

                {/* Text Content */}
                <div>
                  <label htmlFor="text_content" className="block text-sm font-medium text-gray-700">
                    Plain Text Content (Optional)
                  </label>
                  <textarea
                    id="text_content"
                    name="text_content"
                    rows={10}
                    value={formData.text_content}
                    onChange={handleInputChange}
                    className="mt-1 block w-full border-gray-300 rounded-md shadow-sm focus:ring-blue-500 focus:border-blue-500 sm:text-sm"
                    placeholder="Plain text version of your email..."
                  />
                </div>
              </CardContent>
            </Card>
          </div>

          {/* Sidebar */}
          <div className="space-y-6">
            {/* Recipients */}
            <Card>
              <CardHeader>
                <h3 className="text-lg font-medium text-gray-900">Recipients</h3>
              </CardHeader>
              <CardContent>
                <div className="space-y-3">
                  {contactLists.map((list) => (
                    <label key={list.id} className="flex items-center">
                      <input
                        type="checkbox"
                        checked={formData.contact_list_ids.includes(list.id)}
                        onChange={(e) => handleContactListChange(list.id, e.target.checked)}
                        className="h-4 w-4 text-blue-600 focus:ring-blue-500 border-gray-300 rounded"
                      />
                      <div className="ml-3">
                        <div className="text-sm font-medium text-gray-900">{list.name}</div>
                        <div className="text-sm text-gray-500">
                          {list.contact_count.toLocaleString()} contacts
                        </div>
                        {list.description && (
                          <div className="text-xs text-gray-400">{list.description}</div>
                        )}
                      </div>
                    </label>
                  ))}
                </div>
                <div className="mt-4 pt-4 border-t border-gray-200">
                  <p className="text-sm text-gray-600">
                    Total recipients: {formData.contact_list_ids.reduce((total, listId) => {
                      const list = contactLists.find(l => l.id === listId);
                      return total + (list?.contact_count || 0);
                    }, 0).toLocaleString()}
                  </p>
                </div>
              </CardContent>
            </Card>

            {/* Scheduling */}
            <Card>
              <CardHeader>
                <h3 className="text-lg font-medium text-gray-900">Schedule</h3>
              </CardHeader>
              <CardContent>
                <div>
                  <label htmlFor="scheduled_at" className="block text-sm font-medium text-gray-700">
                    Send Date & Time
                  </label>
                  <input
                    type="datetime-local"
                    id="scheduled_at"
                    name="scheduled_at"
                    value={formData.scheduled_at}
                    onChange={handleInputChange}
                    className="mt-1 block w-full border-gray-300 rounded-md shadow-sm focus:ring-blue-500 focus:border-blue-500 sm:text-sm"
                  />
                  <p className="mt-1 text-sm text-gray-500">
                    Leave empty to send immediately
                  </p>
                </div>
              </CardContent>
            </Card>

            {/* Preview */}
            {showPreview && (
              <Card>
                <CardHeader>
                  <h3 className="text-lg font-medium text-gray-900">Preview</h3>
                </CardHeader>
                <CardContent>
                  <div className="border border-gray-200 rounded-lg p-4 max-h-96 overflow-y-auto">
                    <div
                      className="prose prose-sm max-w-none"
                      dangerouslySetInnerHTML={{
                        __html: formData.html_content || '<p class="text-gray-500">No content to preview</p>'
                      }}
                    />
                  </div>
                </CardContent>
              </Card>
            )}
          </div>
        </div>
      </div>
    </DashboardLayout>
  );
}
